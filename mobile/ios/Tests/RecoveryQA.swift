import Foundation
import CryptoKit
@main struct RecoveryQA {
    static func main() async throws {
        let reserve = Catalog.storageReserve
        precondition(Catalog.storageAllows(available: reserve + 10, required: 10))
        precondition(!Catalog.storageAllows(available: reserve + 9, required: 10))
        precondition(!Catalog.storageAllows(available: reserve - 1, required: 0))
        precondition(!Catalog.storageAllows(available: Int64.max, required: Int64.max))
        print("PASS storage reserve, exact boundary, insufficient capacity and overflow safety")
        let fm=FileManager.default,root=fm.temporaryDirectory.appendingPathComponent("JWVD-RecoveryQA-"+UUID().uuidString)
        try fm.createDirectory(at:root,withIntermediateDirectories:false);defer{try? fm.removeItem(at:root)}
        let source=Data("abcdefghijklmnop".utf8),sum=Insecure.MD5.hash(data:source).map{String(format:"%02x",$0)}.joined()
        let url=URL(string:"https://example.invalid/synthetic.mp4")!
        let cache=root.appendingPathComponent("cache"),size=Int64(source.count)
        func reply(_ request:URLRequest,full:Bool=false,bad:Bool=false)throws->(URL,HTTPURLResponse) {
            let range=request.value(forHTTPHeaderField:"Range")!.dropFirst(6).split(separator:"-").map{Int($0)!}
            let file=root.appendingPathComponent(UUID().uuidString)
            try (full ? source : source.subdata(in:range[0]..<(range[1]+1))).write(to:file)
            let header=bad ? "bytes 0-0/16" : "bytes \(range[0])-\(range[1])/\(source.count)"
            let response=HTTPURLResponse(url:url,statusCode:full ? 200:206,httpVersion:"HTTP/1.1",headerFields:["Content-Range":header])!
            return (file,response)
        }
        let part=cache.appendingPathComponent(PersistentDownload.key(url,size:size,md5:sum)+".part")
        var count=0
        do {
            _=try await PersistentDownload.fetch(url,size:size,md5:sum,root:cache,chunkSize:4){ request in
                count+=1
                if count==2 {throw CancellationError()}
                return try reply(request)
            };fatalError("interruption expected")
        } catch is CancellationError {}
        let partial=try Data(contentsOf:part);precondition(partial==source.prefix(4))
        var starts:[String]=[]
        let result=try await PersistentDownload.fetch(url,size:size,md5:sum,root:cache,chunkSize:4){ request in
            starts.append(request.value(forHTTPHeaderField:"Range")!);return try reply(request)
        }
        let bytes=try Data(contentsOf:result);precondition(bytes==source && starts.first=="bytes=4-7")
        precondition(!fm.fileExists(atPath:part.path))
        try fm.removeItem(at:result)
        do {
            _=try await PersistentDownload.fetch(url,size:size,md5:sum,root:cache,chunkSize:4){try reply($0,bad:true)}
            fatalError("bad range accepted")
        } catch {}
        let empty=try Data(contentsOf:part);precondition(empty.isEmpty)
        let fallback=try await PersistentDownload.fetch(url,size:size,md5:sum,root:cache,chunkSize:4){try reply($0,full:true)}
        let full=try Data(contentsOf:fallback);precondition(full==source);try fm.removeItem(at:fallback)
        let wrong=String(repeating:"0",count:32)
        do {
            _=try await PersistentDownload.fetch(url,size:size,md5:wrong,root:cache,chunkSize:4){try reply($0)}
            fatalError("bad checksum accepted")
        } catch {}
        precondition(!fm.fileExists(atPath:cache.appendingPathComponent(PersistentDownload.key(url,size:size,md5:wrong)+".part").path))
        print("PASS persistent partial, resumed offset, bad range reject, HTTP 200 fallback, MD5 failure cleanup")
        let vault=root.appendingPathComponent("vault"),file=root.appendingPathComponent("owned.mp4")
        try source.write(to:file)
        try LocalVault.store(file,root:vault)
        let active=try LocalVault.list(vault,trash:false);precondition(active.count==1)
        let id=active[0].id
        try LocalVault.move(id,root:vault,toTrash:true)
        let trashed=try LocalVault.list(vault,trash:true);precondition(trashed.count==1 && trashed[0].id==id)
        try LocalVault.move(id,root:vault,toTrash:false)
        let restored=try LocalVault.list(vault,trash:false);precondition(restored.count==1)
        let original=try Data(contentsOf:file);precondition(original==source)
        let payload=vault.appendingPathComponent("Active").appendingPathComponent(id.uuidString).appendingPathComponent("payload")
        try Data("tampered".utf8).write(to:payload)
        do {try LocalVault.move(id,root:vault,toTrash:true);fatalError("tamper accepted")}catch{}
        precondition(fm.fileExists(atPath:payload.path))
        print("PASS private managed copy, trash, restore, source intact, tamper refused")
    }
}
