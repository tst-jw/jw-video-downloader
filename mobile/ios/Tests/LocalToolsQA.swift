import Foundation
import CoreGraphics

@main struct LocalToolsQA {
    static func main() throws {
        let fm=FileManager.default, root=fm.temporaryDirectory.appendingPathComponent("JWVD-LocalQA-"+UUID().uuidString)
        try fm.createDirectory(at:root,withIntermediateDirectories:false)
        defer {try? fm.removeItem(at:root)}
        let video=root.appendingPathComponent("fixture.mp4")
        try Data("abc".utf8).write(to:video)
        let json=Data(#"{"guid":"qa","title":"Vidéo test","files":[{"progressiveDownloadURL":"https://www.jw.org/fixture.mp4","filesize":3,"label":"720p","mimetype":"video/mp4","checksum":"900150983cd24fb0d6963f7d28e17f72"}]}"#.utf8)
        let m=try JSONDecoder().decode(Media.self,from:json)
        let other=root.appendingPathComponent("unknown.mov")
        try Data("other".utf8).write(to:other)
        try fm.createSymbolicLink(at:root.appendingPathComponent("alias.mp4"),withDestinationURL:video)
        let scan=try LocalTools.scan(root,media:[m])
        precondition(scan.rows.count==2 && scan.verified==1)
        precondition(scan.rows.first(where:{$0.path=="fixture.mp4"})?.sha=="ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        let current=try Data(contentsOf:video);precondition(current==Data("abc".utf8))
        print("PASS read-only scan, known MD5, SHA256, unknown and symlink skip")
        let srt=Data("1\n00:00:01,000 --> 00:00:02,000\nBonjour & <test> é\n\n2\n00:00:03,000 --> 00:00:04,000\nDeuxième phrase\n".utf8)
        let text=try LocalTools.transcript(srt)
        precondition(text=="Bonjour & <test> é\nDeuxième phrase")
        let long=Array(repeating:text,count:200).joined(separator:"\n")
        let word=LocalTools.word(long),pdf=try LocalTools.pdf(long)
        let output=URL(fileURLWithPath:CommandLine.arguments[1],isDirectory:true)
        try word.write(to:output.appendingPathComponent("fixture.docx"))
        try pdf.write(to:output.appendingPathComponent("fixture.pdf"))
        guard let doc=CGPDFDocument(output.appendingPathComponent("fixture.pdf") as CFURL) else {fatalError("PDF invalid")}
        precondition(doc.numberOfPages>1)
        print("PASS subtitle text, DOCX ZIP, native multipage PDF \(doc.numberOfPages) pages")
    }
}
