import Foundation
import CryptoKit

struct Language: Codable, Identifiable {
    let code: String
    let name: String
    var id: String { code }
}
struct CategoryLink: Codable, Identifiable {
    let key: String
    let name: String
    let tags: [String]?
    var id: String { key }
}
struct VideoFile: Codable {
    let progressiveDownloadURL: String?
    let filesize: Int64?
    let label: String?
    let mimetype: String?
    let checksum: String?
    let subtitled: Bool?
    let subtitles: Subtitle?
    let modifiedDatetime: String?
    struct Subtitle: Codable { let url: String? }
    var height: Int { Int((label ?? "").filter { $0.isASCII && $0.isNumber }) ?? 0 }
}
struct Media: Codable, Identifiable {
    let guid: String?
    let languageAgnosticNaturalKey: String?
    let title: String?
    let firstPublished: String?
    let files: [VideoFile]?
    var id: String { guid ?? languageAgnosticNaturalKey ?? title ?? "" }
    func pick(_ quality: Int, subtitled: Bool) -> VideoFile? {
        var variants = (files ?? []).filter { $0.mimetype == "video/mp4" && $0.height > 0 && Catalog.trusted($0.progressiveDownloadURL) != nil }
        if variants.contains(where: { ($0.subtitled ?? false) == subtitled }) {
            variants = variants.filter { ($0.subtitled ?? false) == subtitled }
        }
        let sorted = variants.sorted { $0.height < $1.height }
        return sorted.last(where: { $0.height <= quality }) ?? sorted.first
    }
}
struct Category: Codable {
    let name: String?
    let subcategories: [CategoryLink]?
    let media: [Media]?
}
struct Catalog {
    struct Failure: LocalizedError {
        let message: String
        var errorDescription: String? { message }
    }
    private struct Languages: Codable { let languages: [Language] }
    private struct Listing: Codable {
        let category: Category
        let pagination: Pagination?
        struct Pagination: Codable { let totalCount: Int? }
    }
    static let base = "https://b.jw-cdn.org/apis/mediator/v1"
    static func trusted(_ raw: String?) -> URL? {
        guard let raw, let url = URL(string: raw), url.scheme?.lowercased() == "https",
              url.user == nil, url.password == nil, url.port == nil || url.port == 443,
              let host = url.host?.lowercased(),
              host == "jw.org" || host.hasSuffix(".jw.org") || host == "jw-cdn.org" || host.hasSuffix(".jw-cdn.org") else { return nil }
        return url
    }
    final class RedirectGuard: NSObject, URLSessionTaskDelegate {
        func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest, completionHandler: @escaping (URLRequest?) -> Void) {
            completionHandler(Catalog.trusted(request.url?.absoluteString) == nil ? nil : request)
        }
    }
    static let session: URLSession = {
        let config = URLSessionConfiguration.ephemeral
        config.timeoutIntervalForRequest = 30
        config.timeoutIntervalForResource = 1800
        return URLSession(configuration: config, delegate: RedirectGuard(), delegateQueue: nil)
    }()
    private static func get<T: Decodable>(_ path: String) async throws -> T {
        guard let url = trusted(base + path) else { throw Failure(message:"Adresse invalide") }
        let (data, response) = try await session.data(from:url)
        guard (response as? HTTPURLResponse)?.statusCode == 200, data.count <= 24*1024*1024 else { throw Failure(message:"Réponse catalogue invalide") }
        return try JSONDecoder().decode(T.self,from:data)
    }
    static func languages() async throws -> [Language] {
        let response: Languages = try await get("/languages/F/web?clientType=www")
        return response.languages.sorted { $0.name.localizedCaseInsensitiveCompare($1.name) == .orderedAscending }
    }
    static func category(_ lang: String, _ key: String, audioDescriptions:Bool = true) async throws -> Category {
        guard lang.range(of:"^[A-Za-z0-9_-]{1,160}$",options:.regularExpression) != nil,
              key.range(of:"^[A-Za-z0-9_-]{1,160}$",options:.regularExpression) != nil else { throw Failure(message:"Identifiant invalide") }
        let path = "/categories/\(lang)/\(key)"
        let basic: Listing = try await get(path+"?detailed=0&clientType=www&mediaLimit=0")
        var media: [Media] = []; var seen = Set<String>()
        for offset in stride(from:0,to:10000,by:100) {
            let listing: Listing = try await get(path+"?detailed=1&clientType=www&limit=100&offset=\(offset)")
            let page = listing.category.media ?? []
            media += page.filter { seen.insert($0.id).inserted && ($0.files ?? []).contains(where:{$0.mimetype == "video/mp4"}) }
            if page.isEmpty || offset+100 >= (listing.pagination?.totalCount ?? 0) { break }
            if offset == 9900 { throw Failure(message:"Pagination excessive") }
        }
        return Category(name: basic.category.name, subcategories: (basic.category.subcategories ?? []).filter { !($0.tags ?? []).contains("WebFeatured") && (audioDescriptions || $0.key != "VODAudioDescriptions") }, media:media)
    }
    private struct MediaResponse: Codable { let media:[Media] }
    static func direct(_ lang:String,_ key:String) async throws -> [Media] {
        guard token(lang),token(key) else { throw Failure(message:"Lien invalide") }
        let response:MediaResponse = try await get("/media-items/\(lang)/\(key)?clientType=www")
        return response.media
    }
    static func token(_ s:String)->Bool { s.range(of:"^[A-Za-z0-9_-]{1,160}$",options:.regularExpression) != nil }
    static func parseFinder(_ raw:String, fallback:String) throws -> (String,String) {
        guard let url=trusted(raw.trimmingCharacters(in:.whitespacesAndNewlines)),let host=url.host?.lowercased(),host=="jw.org" || host.hasSuffix(".jw.org"),
              let components=URLComponents(url:url,resolvingAgainstBaseURL:false),
              let key=components.queryItems?.first(where:{$0.name=="lank"})?.value else {throw Failure(message:"Lien vidéo JW.org requis")}
        let lang=components.queryItems?.first(where:{$0.name=="wtlocale"})?.value?.uppercased() ?? fallback
        guard token(lang),token(key) else {throw Failure(message:"Lien invalide")}
        return (lang,key)
    }
    static func index(_ lang:String,audioDescriptions:Bool) async throws -> [Media] {
        var queue=["VideoOnDemand"], seen=Set<String>(), ids=Set<String>(), result:[Media]=[]
        var at=0
        while at<queue.count {
            try Task.checkCancellation()
            let key=queue[at];at+=1
            guard seen.insert(key).inserted else {continue}
            guard seen.count<=1000,result.count<=100000 else {throw Failure(message:"Catalogue trop volumineux")}
            let c=try await category(lang,key,audioDescriptions:audioDescriptions)
            queue += (c.subcategories ?? []).map(\.key)
            for m in c.media ?? [] where ids.insert(m.id).inserted {result.append(m)}
        }
        return result
    }
    static func matches(_ title:String,_ query:String)->Bool {
        query.split(whereSeparator:{$0.isWhitespace}).allSatisfy{ title.range(of:String($0),options:[.caseInsensitive,.diacriticInsensitive]) != nil }
    }
    static func inPeriod(_ m:Media, since:String,kind:Int)->Bool {
        let pub=String((m.firstPublished ?? "").prefix(10))
        let updated=m.files?.compactMap{ $0.modifiedDatetime }.map{String($0.prefix(10))}.max() ?? ""
        let recent=pub.count==10 && pub>=since
        let changed=updated.count==10 && updated>=since && updated>pub
        return kind==1 ? recent : (kind==2 ? changed : (recent||changed))
    }
    static func finder(_ lang:String,_ key:String)->URL? {
        guard lang.range(of:"^[A-Za-z0-9_-]{1,160}$",options:.regularExpression) != nil,key.range(of:"^[A-Za-z0-9_-]{1,160}$",options:.regularExpression) != nil else { return nil }
        return trusted("https://www.jw.org/finder?wtlocale="+lang+"&lank="+key+"&srcid=share")
    }
    static func subtitle(_ file:VideoFile) async throws -> Data {
        guard let url=trusted(file.subtitles?.url) else { throw Failure(message:"Sous-titres indisponibles") }
        let (data,response)=try await session.data(from:url)
        guard (response as? HTTPURLResponse)?.statusCode==200 else { throw Failure(message:"Sous-titres refusés") }
        try Task.checkCancellation()
        return try PortableTools.subtitle(data)
    }

    // Mobile downloads must leave room for the device and other apps.
    static let storageReserve: Int64 = 256 * 1024 * 1024
    static func storageAllows(available: Int64, required: Int64) -> Bool {
        available >= storageReserve && required >= 0 && required <= available - storageReserve
    }
    static func requireStorage(at directory: URL, required: Int64) throws {
        let attributes = try FileManager.default.attributesOfFileSystem(forPath: directory.path)
        guard let free = attributes[.systemFreeSize] as? NSNumber,
              storageAllows(available: free.int64Value, required: required) else {
            throw Failure(message: "Espace disque insuffisant (réserve de 256 Mio).")
        }
    }

    static func download(_ file: VideoFile) async throws -> URL {
        guard let url = trusted(file.progressiveDownloadURL) else { throw Failure(message:"URL non autorisée") }
        try requireStorage(at: FileManager.default.temporaryDirectory, required: max(0, file.filesize ?? 0))
        if let size=file.filesize,size>0,let md5=file.checksum,md5.range(of:"^[a-fA-F0-9]{32}$",options:.regularExpression) != nil {
            return try await PersistentDownload.fetch(url,size:size,md5:md5,root:PersistentDownload.root()){ request in
                let (temp,response)=try await session.download(for:request)
                guard let http=response as? HTTPURLResponse else {try? FileManager.default.removeItem(at:temp);throw Failure(message:"Réponse HTTP invalide")}
                return (temp,http)
            }
        }
        let (temp,response) = try await session.download(from:url)
        defer { try? FileManager.default.removeItem(at:temp) }
        guard (response as? HTTPURLResponse)?.statusCode == 200 else { throw Failure(message:"Téléchargement refusé") }
        let handle = try FileHandle(forReadingFrom:temp)
        defer { try? handle.close() }
        var md5 = Insecure.MD5(), count: Int64 = 0
        while let block = try handle.read(upToCount:65536), !block.isEmpty {
            try Task.checkCancellation()
            md5.update(data:block); count += Int64(block.count)
        }
        if let size = file.filesize, size>0, size != count { throw Failure(message:"Taille incorrecte") }
        let digest = md5.finalize().map { String(format:"%02x",$0) }.joined()
        if let checksum = file.checksum, !checksum.isEmpty, checksum.lowercased() != digest { throw Failure(message:"MD5 incorrect") }
        let target = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString+".mp4")
        try FileManager.default.moveItem(at:temp,to:target)
        return target
    }
}
