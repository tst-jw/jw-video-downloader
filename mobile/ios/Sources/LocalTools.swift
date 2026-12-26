import Foundation
import CryptoKit
import CoreGraphics
import CoreText

enum LocalTools {
    struct ScanRow { let path:String; let size:Int64; let sha:String; let title:String; let status:String }
    struct ScanResult {
        let rows:[ScanRow]
        var verified:Int { rows.filter{$0.status=="MD5 vérifié"}.count }
        var data:Data {
            var lines=["Chemin;Octets;SHA-256;Titre;État"]
            for row in rows {lines.append([row.path,String(row.size),row.sha,row.title,row.status].map(PortableTools.csvField).joined(separator:";"))}
            return Data(("\u{FEFF}"+lines.joined(separator:"\r\n")+"\r\n").utf8)
        }
    }
    static func scan(_ root:URL,media:[Media])throws->ScanResult {
        guard !PortableTools.protectedFolder(root),!PortableTools.protectedFolder(root.resolvingSymlinksInPath()) else {throw Catalog.Failure(message:"Dossier protégé")}
        let fm=FileManager.default
        var entries:[String:[(String,VideoFile)]]=[:]
        for m in media {
            for f in m.files ?? [] where f.mimetype=="video/mp4" {
                guard let url=Catalog.trusted(f.progressiveDownloadURL) else {continue}
                let name=url.lastPathComponent.lowercased()
                let renamed=PortableTools.organizedName(m.title ?? "Vidéo",f,original:false,ext:"mp4").lowercased()
                for key in Set([name,renamed]) {entries[key,default:[]].append((m.title ?? "",f))}
            }
        }
        let keys:[URLResourceKey]=[.isRegularFileKey,.isDirectoryKey,.isSymbolicLinkKey,.fileSizeKey]
        guard let iter=fm.enumerator(at:root,includingPropertiesForKeys:keys,options:[.skipsHiddenFiles,.skipsPackageDescendants],errorHandler:{_,_ in false}) else {throw Catalog.Failure(message:"Dossier inaccessible")}
        let prefix=root.standardizedFileURL.path+"/"
        var rows:[ScanRow]=[],seen=0,total:Int64=0
        while let f=iter.nextObject() as? URL {
            try Task.checkCancellation()
            seen+=1
            guard seen<=20000,rows.count<10000 else {throw Catalog.Failure(message:"Limite d’analyse atteinte")}
            let v=try f.resourceValues(forKeys:Set(keys))
            if v.isSymbolicLink==true || PortableTools.protectedFolder(f) {iter.skipDescendants();continue}
            guard v.isRegularFile==true,["mp4","mov","m4v","mkv","webm"].contains(f.pathExtension.lowercased()) else {continue}
            let full=f.standardizedFileURL.path
            guard full.hasPrefix(prefix) else {continue}
            let h=try FileHandle(forReadingFrom:f)
            var sha=SHA256(),md5=Insecure.MD5(),size:Int64=0
            do {
                defer {try? h.close()}
                while let b=try h.read(upToCount:65536),!b.isEmpty {
                    try Task.checkCancellation()
                    size+=Int64(b.count);total+=Int64(b.count)
                    guard total<=100*1024*1024*1024 else {throw Catalog.Failure(message:"Limite de 100 Gio atteinte")}
                    sha.update(data:b);md5.update(data:b)
                }
            }
            let digest=md5.finalize().map{String(format:"%02x",$0)}.joined()
            let shaText=sha.finalize().map{String(format:"%02x",$0)}.joined()
            let possible=entries[f.lastPathComponent.lowercased()] ?? []
            let match=possible.first{ item in item.1.checksum?.lowercased()==digest && (item.1.filesize ?? size)==size }
            let status=match != nil ? "MD5 vérifié" : possible.isEmpty ? "Non identifié" : "Non vérifié"
            rows.append(ScanRow(path:String(full.dropFirst(prefix.count)),size:size,sha:shaText,title:match?.0 ?? "",status:status))
        }
        return ScanResult(rows:rows.sorted{$0.path<$1.path})
    }
    static func transcript(_ data:Data)throws->String {
        guard data.count<=16*1024*1024,let raw=String(data:data,encoding:.utf8) else {throw Catalog.Failure(message:"Fichier texte invalide ou trop volumineux")}
        let clean=raw.replacingOccurrences(of:"\u{FEFF}",with:"").replacingOccurrences(of:"\r\n",with:"\n").replacingOccurrences(of:"\r",with:"\n")
        var lines:[String]=[]
        for block in clean.components(separatedBy:"\n\n") {
            let ls=block.components(separatedBy:"\n")
            if let time=ls.firstIndex(where:{$0.contains("-->")}) {
                lines += ls.dropFirst(time+1).filter{!$0.trimmingCharacters(in:.whitespacesAndNewlines).isEmpty}
            } else if clean.contains("-->") {continue}
            else {lines += ls}
        }
        let text=lines.joined(separator:"\n").trimmingCharacters(in:.whitespacesAndNewlines)
        guard !text.isEmpty,text.utf16.count<=1500000 else {throw Catalog.Failure(message:"Transcription vide ou trop longue")}
        return text
    }
    static func xml(_ text:String)->String {
        let safe=text.unicodeScalars.filter{ $0.value==9 || $0.value==10 || $0.value==13 || ($0.value>=32 && $0.value != 0xfffe && $0.value != 0xffff) }.map(String.init).joined()
        return safe.replacingOccurrences(of:"&",with:"&amp;").replacingOccurrences(of:"<",with:"&lt;").replacingOccurrences(of:">",with:"&gt;")
    }
    private static func crc(_ d:Data)->UInt32 {
        var c:UInt32=0xffffffff
        for b in d {c ^= UInt32(b);for _ in 0..<8 {c=(c>>1)^((c&1)==1 ? 0xedb88320:0)}}
        return c ^ 0xffffffff
    }
    private static func zip(_ entries:[(String,Data)])->Data {
        var output=Data(),central=Data()
        func u16(_ n:UInt16)->Data {Data([UInt8(truncatingIfNeeded:n),UInt8(truncatingIfNeeded:n>>8)])}
        func u32(_ n:UInt32)->Data {u16(UInt16(truncatingIfNeeded:n))+u16(UInt16(truncatingIfNeeded:n>>16))}
        for (name,data) in entries {
            let n=Data(name.utf8),size=UInt32(data.count),sum=crc(data),offset=UInt32(output.count)
            for part in [u32(0x04034b50),u16(20),u16(0),u16(0),u16(0),u16(33),u32(sum),u32(size),u32(size),u16(UInt16(n.count)),u16(0),n,data] {output.append(part)}
            for part in [u32(0x02014b50),u16(20),u16(20),u16(0),u16(0),u16(0),u16(33),u32(sum),u32(size),u32(size),u16(UInt16(n.count)),u16(0),u16(0),u16(0),u16(0),u32(0),u32(offset),n] {central.append(part)}
        }
        let offset=UInt32(output.count),size=UInt32(central.count),count=UInt16(entries.count)
        for part in [central,u32(0x06054b50),u16(0),u16(0),u16(count),u16(count),u32(size),u32(offset),u16(0)] {output.append(part)}
        return output
    }
    static func word(_ text:String)->Data {
        let body=text.components(separatedBy:"\n").map{"<w:p><w:r><w:t xml:space=\"preserve\">"+xml($0)+"</w:t></w:r></w:p>"}.joined()
        let document="<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>"+body+"<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/></w:sectPr></w:body></w:document>"
        let types="<?xml version=\"1.0\" encoding=\"UTF-8\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/></Types>"
        let rel="<?xml version=\"1.0\" encoding=\"UTF-8\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>"
        return zip([("[Content_Types].xml",Data(types.utf8)),("_rels/.rels",Data(rel.utf8)),("word/document.xml",Data(document.utf8))])
    }
    static func pdf(_ text:String)throws->Data {
        let bytes=NSMutableData()
        guard let consumer=CGDataConsumer(data:bytes as CFMutableData) else {throw Catalog.Failure(message:"Création PDF impossible")}
        var box=CGRect(x:0,y:0,width:595,height:842)
        guard let ctx=CGContext(consumer:consumer,mediaBox:&box,nil) else {throw Catalog.Failure(message:"Création PDF impossible")}
        let font=CTFontCreateWithName("Helvetica" as CFString,11,nil)
        let attr=NSAttributedString(string:text,attributes:[NSAttributedString.Key(kCTFontAttributeName as String):font])
        let frames=CTFramesetterCreateWithAttributedString(attr)
        let path=CGPath(rect:CGRect(x:48,y:48,width:499,height:746),transform:nil)
        var offset=0,pages=0
        while offset<attr.length {
            try Task.checkCancellation()
            let frame=CTFramesetterCreateFrame(frames,CFRange(location:offset,length:0),path,nil)
            let n=CTFrameGetVisibleStringRange(frame).length
            guard n>0,pages<1000 else {ctx.closePDF();throw Catalog.Failure(message:"Pagination PDF excessive")}
            ctx.beginPDFPage(nil);CTFrameDraw(frame,ctx);ctx.endPDFPage()
            offset+=n;pages+=1
        }
        ctx.closePDF()
        return bytes as Data
    }
}
