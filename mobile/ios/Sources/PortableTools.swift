import Foundation
import CryptoKit

enum PortableTools {
    static func safeName(_ raw: String) -> String {
        let forbidden = CharacterSet(charactersIn: "/\\\\:*?\"<>|").union(.controlCharacters)
        let cleaned = raw.unicodeScalars.map { forbidden.contains($0) ? "_" : String($0) }.joined().trimmingCharacters(in: .whitespacesAndNewlines)
        if cleaned.isEmpty || cleaned == "." || cleaned == ".." { return "video" }
        return String(cleaned.prefix(95))
    }
    static func filename(_ title: String, _ label: String, ext: String) -> String {
        safeName(title) + "-" + safeName(label) + "." + ext
    }
    static func protectedFolder(_ url: URL) -> Bool {
        let normalized = url.path.lowercased().filter { $0.isLetter || $0.isNumber }
        return normalized.contains("jwlibrary") || normalized.contains("orgjw")
    }
    static func csvField(_ raw:String)->String {
        let v = raw.first.map { "=+-@\t\r\n".contains($0) } == true ? "'"+raw : raw
        return "\""+v.replacingOccurrences(of:"\"",with:"\"\"")+"\""
    }
    static func csv(_ list:[Media],lang:String,quality:Int,subtitled:Bool)->Data {
        var lines=["Titre;Langue;Qualité;Taille;Publication;Mise à jour;Lien JW.org"]
        for m in list {
            guard let f=m.pick(quality,subtitled:subtitled) else {continue}
            let update=(m.files ?? []).compactMap(\.modifiedDatetime).max() ?? ""
            let link=Catalog.finder(lang,m.languageAgnosticNaturalKey ?? "")?.absoluteString ?? ""
            lines.append([m.title ?? "",lang,f.label ?? "",String(f.filesize ?? 0),m.firstPublished ?? "",update,link].map(csvField).joined(separator:";"))
        }
        return Data(("\u{FEFF}"+lines.joined(separator:"\r\n")+"\r\n").utf8)
    }
    static func organizedFolders(_ categories:[String],mode:Int,template:String,lang:String,published:String?) throws -> [String] {
        let source=categories.isEmpty ? ["Autres vidéos"] : categories
        let year=published.map { String($0.prefix(4)) }.flatMap { $0.count==4 && $0.allSatisfy(\.isNumber) ? $0 : nil } ?? "Sans année"
        var parts:[String]
        switch mode {
        case 0: parts=[source.joined(separator:", ")]
        case 1: parts=source
        case 2: parts=[source[0]]
        case 3: parts=[]
        case 4:
            parts=template.replacingOccurrences(of:"\\",with:"/").split(separator:"/").map { part in
                String(part).replacingOccurrences(of:"{Catégorie}",with:source[0])
                    .replacingOccurrences(of:"{Sous-catégorie}",with:source.count>1 ? source[1] : "Autres")
                    .replacingOccurrences(of:"{Année}",with:year)
                    .replacingOccurrences(of:"{Langue}",with:lang)
                    .replacingOccurrences(of:"{Chemin}",with:source.joined(separator:", "))
            }.filter{ !$0.trimmingCharacters(in:.whitespacesAndNewlines).isEmpty }
        default: throw Catalog.Failure(message:"Mode de classement invalide")
        }
        guard parts.count<=8 else { throw Catalog.Failure(message:"8 niveaux maximum") }
        return parts.map(safeName)
    }
    static func organizedName(_ title:String,_ file:VideoFile,original:Bool,ext:String)->String {
        let code=Catalog.trusted(file.progressiveDownloadURL).map{$0.deletingPathExtension().lastPathComponent} ?? (file.label ?? "video")
        return (original ? safeName(code) : safeName(title)+" ("+safeName(code)+")")+"."+ext
    }
    static func fingerprint(_ file:URL)throws->(Int64,SHA256.Digest) {
        let info=try file.resourceValues(forKeys:[.isRegularFileKey,.isSymbolicLinkKey])
        guard info.isRegularFile==true,info.isSymbolicLink != true else {throw Catalog.Failure(message:"Fichier non régulier")}
        let h=try FileHandle(forReadingFrom:file);defer{try? h.close()}
        var hash=SHA256(),count:Int64=0
        while let block=try h.read(upToCount:65536),!block.isEmpty {
            try Task.checkCancellation()
            hash.update(data:block);count+=Int64(block.count)
        }
        return (count,hash.finalize())
    }
    static func exportCopies(_ files:[URL],to target:URL,relativeTo root:URL?=nil)throws->(Int,Int) {
        let fm=FileManager.default
        guard !protectedFolder(target), !protectedFolder(target.resolvingSymlinksInPath()) else {throw Catalog.Failure(message:"Dossier JW Library refusé")}
        var isDirectory:ObjCBool=false
        guard fm.fileExists(atPath:target.path,isDirectory:&isDirectory),isDirectory.boolValue else {throw Catalog.Failure(message:"Dossier indisponible")}
        var ok=0,skipped=0
        for file in files {
            do {
                try Task.checkCancellation()
                var components=[file.lastPathComponent]
                if let root {
                    let prefix=root.standardizedFileURL.path+"/", f=file.standardizedFileURL.path
                    guard f.hasPrefix(prefix) else {throw Catalog.Failure(message:"Fichier hors dossier de préparation")}
                    components=String(f.dropFirst(prefix.count)).split(separator:"/").map(String.init)
                }
                guard !components.isEmpty,components.count<=9,components.allSatisfy({ !$0.isEmpty && $0 != "." && $0 != ".." && !$0.contains("/") && !$0.contains("\\") }) else {throw Catalog.Failure(message:"Chemin invalide")}
                var parent=target
                for part in components.dropLast() {
                    let next=parent.appendingPathComponent(part,isDirectory:true)
                    guard !protectedFolder(next),!protectedFolder(next.resolvingSymlinksInPath()) else {throw Catalog.Failure(message:"Dossier protégé")}
                    var dir:ObjCBool=false
                    if fm.fileExists(atPath:next.path,isDirectory:&dir) {
                        let info=try next.resourceValues(forKeys:[.isSymbolicLinkKey])
                        guard dir.boolValue,info.isSymbolicLink != true else {throw Catalog.Failure(message:"Dossier non régulier")}
                    } else {try fm.createDirectory(at:next,withIntermediateDirectories:false)}
                    parent=next
                }
                let dest=parent.appendingPathComponent(components.last!)
                guard !fm.fileExists(atPath:dest.path) else {skipped+=1;continue}
                let stage=parent.appendingPathComponent(".jwvd-"+UUID().uuidString+".partial")
                guard !fm.fileExists(atPath:stage.path) else {throw Catalog.Failure(message:"Fichier temporaire déjà présent")}
                defer {try? fm.removeItem(at:stage)}
                let before=try fingerprint(file)
                try fm.copyItem(at:file,to:stage)
                let after=try fingerprint(stage)
                guard before.0==after.0,before.1==after.1 else {throw Catalog.Failure(message:"Copie non vérifiée")}
                try Task.checkCancellation()
                // Move within the same destination directory; FileManager refuses existing destinations.
                try fm.moveItem(at:stage,to:dest)
                let final=try fingerprint(dest)
                guard final.0==before.0,final.1==before.1 else {throw Catalog.Failure(message:"Intégrité finale incorrecte")}
                ok+=1
            } catch is CancellationError {throw CancellationError()} catch {skipped+=1}
        }
        return (ok,skipped)
    }
    static func subtitle(_ data: Data) throws -> Data {
        guard data.count <= 16*1024*1024, let original = String(data:data,encoding:.utf8) else { throw Catalog.Failure(message:"WebVTT invalide") }
        let raw = original.replacingOccurrences(of:"\u{FEFF}",with:"").replacingOccurrences(of:"\r\n",with:"\n").replacingOccurrences(of:"\r",with:"\n")
        guard raw.hasPrefix("WEBVTT") else { throw Catalog.Failure(message:"WebVTT invalide") }
        let ts = try NSRegularExpression(pattern:"^((?:[0-9]{2,}:)?[0-9]{2}:[0-9]{2}\\.[0-9]{3})\\s+-->\\s+((?:[0-9]{2,}:)?[0-9]{2}:[0-9]{2}\\.[0-9]{3})(?:\\s.*)?$")
        var cues:[String]=[]
        func time(_ t:String)->String { (t.split(separator:":").count == 2 ? "00:"+t : t).replacingOccurrences(of:".",with:",") }
        for block in raw.components(separatedBy:"\n\n") {
            let lines=block.components(separatedBy:"\n")
            guard let idx=lines.firstIndex(where:{$0.contains("-->")}), let m=ts.firstMatch(in:lines[idx],range:NSRange(lines[idx].startIndex...,in:lines[idx])), let a=Range(m.range(at:1),in:lines[idx]),let b=Range(m.range(at:2),in:lines[idx]), idx+1<lines.count else { continue }
            let text=lines[(idx+1)...].joined(separator:"\n").trimmingCharacters(in:.newlines)
            guard !text.isEmpty else { continue }
            cues.append("\(cues.count+1)\n\(time(String(lines[idx][a]))) --> \(time(String(lines[idx][b])))\n"+text)
        }
        guard !cues.isEmpty else { throw Catalog.Failure(message:"Aucun sous-titre valide") }
        return Data((cues.joined(separator:"\n\n")+"\n").utf8)
    }
}
