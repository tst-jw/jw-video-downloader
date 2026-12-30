import Foundation
import CryptoKit

enum PersistentDownload {
    typealias Fetch = (URLRequest) async throws -> (URL,HTTPURLResponse)
    static let chunk:Int64=4*1024*1024
    static func key(_ url:URL,size:Int64,md5:String)->String {
        SHA256.hash(data:Data((url.absoluteString+"|"+String(size)+"|"+md5.lowercased()).utf8)).map{String(format:"%02x",$0)}.joined()
    }
    static func verified(_ url:URL,size:Int64,md5:String)throws->Bool {
        let handle=try FileHandle(forReadingFrom:url);defer{try? handle.close()}
        var h=Insecure.MD5(),n:Int64=0
        while let block=try handle.read(upToCount:65536),!block.isEmpty {
            try Task.checkCancellation();h.update(data:block);n+=Int64(block.count)
        }
        return n==size && h.finalize().map{String(format:"%02x",$0)}.joined()==md5.lowercased()
    }
    static func root()throws->URL {
        let base=try FileManager.default.url(for:.applicationSupportDirectory,in:.userDomainMask,appropriateFor:nil,create:true)
        var r=base.appendingPathComponent("JWVD-Resume",isDirectory:true)
        try FileManager.default.createDirectory(at:r,withIntermediateDirectories:true)
        var values=URLResourceValues();values.isExcludedFromBackup=true;try? r.setResourceValues(values)
        return r
    }
    static func fetch(_ url:URL,size:Int64,md5:String,root:URL,chunkSize:Int64=chunk,transport:Fetch)async throws->URL {
        guard size>0,md5.range(of:"^[a-fA-F0-9]{32}$",options:.regularExpression) != nil,chunkSize>0,chunkSize<=chunk else {throw Catalog.Failure(message:"Métadonnées de reprise invalides")}
        let fm=FileManager.default
        try fm.createDirectory(at:root,withIntermediateDirectories:true)
        let part=root.appendingPathComponent(key(url,size:size,md5:md5)+".part")
        if !fm.fileExists(atPath:part.path) {guard fm.createFile(atPath:part.path,contents:nil) else {throw Catalog.Failure(message:"Cache indisponible")}}
        let value=try part.resourceValues(forKeys:[.isRegularFileKey,.isSymbolicLinkKey,.fileSizeKey])
        guard value.isRegularFile==true,value.isSymbolicLink != true else {throw Catalog.Failure(message:"Cache non régulier")}
        var offset=Int64(value.fileSize ?? 0)
        if offset>size {try fm.removeItem(at:part);throw Catalog.Failure(message:"Taille partielle invalide")}
        while offset<size {
            try Task.checkCancellation()
            // A server can ignore Range and send the entire file.
            try Catalog.requireStorage(at: root, required: size)
            let end=offset+min(chunkSize,size-offset)-1
            var request=URLRequest(url:url)
            request.setValue("bytes=\(offset)-\(end)",forHTTPHeaderField:"Range")
            request.setValue("identity",forHTTPHeaderField:"Accept-Encoding")
            let (temp,response)=try await transport(request)
            defer {try? fm.removeItem(at:temp)}
            try Task.checkCancellation()
            if response.statusCode==200 {
                // A server ignoring Range may return a full file; never append it.
                guard try verified(temp,size:size,md5:md5) else {throw Catalog.Failure(message:"Réponse complète non vérifiée")}
                try fm.removeItem(at:part)
                let dst=fm.temporaryDirectory.appendingPathComponent(UUID().uuidString+".mp4")
                try fm.moveItem(at:temp,to:dst)
                return dst
            }
            guard response.statusCode==206,
                  response.value(forHTTPHeaderField:"Content-Range")?.trimmingCharacters(in:.whitespacesAndNewlines)=="bytes \(offset)-\(end)/\(size)",
                  (response.value(forHTTPHeaderField:"Content-Encoding") ?? "identity").lowercased()=="identity" else {throw Catalog.Failure(message:"Plage HTTP incohérente")}
            let n=Int64(try temp.resourceValues(forKeys:[.fileSizeKey]).fileSize ?? -1)
            guard n==end-offset+1 else {throw Catalog.Failure(message:"Taille de plage incohérente")}
            let bytes=try Data(contentsOf:temp)
            let h=try FileHandle(forWritingTo:part)
            do {defer{try? h.close()};try h.seek(toOffset:UInt64(offset));try h.write(contentsOf:bytes);try h.synchronize()}
            offset=end+1
        }
        guard try verified(part,size:size,md5:md5) else {
            try fm.removeItem(at:part);throw Catalog.Failure(message:"MD5 final incorrect; reprise effacée")
        }
        let dst=fm.temporaryDirectory.appendingPathComponent(UUID().uuidString+".mp4")
        try fm.moveItem(at:part,to:dst)
        return dst
    }
}
enum LocalVault {
    struct Item:Codable,Identifiable { let id:UUID;let name:String;let sha:String;let bytes:Int64 }
    static func root()throws->URL {
        let base=try FileManager.default.url(for:.applicationSupportDirectory,in:.userDomainMask,appropriateFor:nil,create:true)
        return base.appendingPathComponent("JWVD-LocalVault",isDirectory:true)
    }
    static func folder(_ root:URL,_ trash:Bool)throws->URL {
        let r=root.appendingPathComponent(trash ? "Trash":"Active",isDirectory:true)
        try FileManager.default.createDirectory(at:r,withIntermediateDirectories:true)
        guard try r.resourceValues(forKeys:[.isSymbolicLinkKey]).isSymbolicLink != true else {throw Catalog.Failure(message:"Dossier non régulier")}
        return r
    }
    static func load(_ dir:URL)throws->Item {
        guard try dir.resourceValues(forKeys:[.isDirectoryKey,.isSymbolicLinkKey]).isDirectory==true,
              try dir.resourceValues(forKeys:[.isSymbolicLinkKey]).isSymbolicLink != true else {throw Catalog.Failure(message:"Copie locale non régulière")}
        let item=try JSONDecoder().decode(Item.self,from:Data(contentsOf:dir.appendingPathComponent("receipt.json")))
        guard dir.lastPathComponent==item.id.uuidString else {throw Catalog.Failure(message:"Registre incohérent")}
        let (n,d)=try PortableTools.fingerprint(dir.appendingPathComponent("payload"))
        guard n==item.bytes,d.map({String(format:"%02x",$0)}).joined()==item.sha else {throw Catalog.Failure(message:"Copie locale modifiée")}
        return item
    }
    static func store(_ file:URL,root:URL)throws {
        let fm=FileManager.default;let active=try folder(root,false)
        let (n,d)=try PortableTools.fingerprint(file)
        try Catalog.requireStorage(at: active, required: n)
        let item=Item(id:UUID(),name:file.lastPathComponent,sha:d.map{String(format:"%02x",$0)}.joined(),bytes:n)
        let stage=active.appendingPathComponent(".stage-"+item.id.uuidString)
        let final=active.appendingPathComponent(item.id.uuidString)
        try fm.createDirectory(at:stage,withIntermediateDirectories:false)
        defer {try? fm.removeItem(at:stage)}
        try fm.copyItem(at:file,to:stage.appendingPathComponent("payload"))
        let (n2,d2)=try PortableTools.fingerprint(stage.appendingPathComponent("payload"))
        guard n==n2,d==d2 else {throw Catalog.Failure(message:"Copie locale non vérifiée")}
        try JSONEncoder().encode(item).write(to:stage.appendingPathComponent("receipt.json"),options:.withoutOverwriting)
        try fm.moveItem(at:stage,to:final)
    }
    static func list(_ root:URL,trash:Bool)throws->[Item] {
        let dir=try folder(root,trash)
        return try FileManager.default.contentsOfDirectory(at:dir,includingPropertiesForKeys:nil,options:[.skipsHiddenFiles]).map{ file in
            let item=try JSONDecoder().decode(Item.self,from:Data(contentsOf:file.appendingPathComponent("receipt.json")))
            guard file.lastPathComponent==item.id.uuidString else {throw Catalog.Failure(message:"Registre incohérent")}
            return item
        }.sorted{$0.name<$1.name}
    }
    static func move(_ id:UUID,root:URL,toTrash:Bool)throws {
        let fm=FileManager.default
        let src=try folder(root,!toTrash).appendingPathComponent(id.uuidString)
        let dst=try folder(root,toTrash).appendingPathComponent(id.uuidString)
        _=try load(src)
        guard !fm.fileExists(atPath:dst.path) else {throw Catalog.Failure(message:"Conflit de restauration")}
        try fm.moveItem(at:src,to:dst)
    }
}
