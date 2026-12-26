import Foundation
@main struct PortableToolsQA {
    static func main() async throws {
        let vtt = Data("WEBVTT\n\n00:01.000 --> 00:02.500\nTexte de test\n\n".utf8)
        let srt = try PortableTools.subtitle(vtt)
        precondition(String(decoding:srt,as:UTF8.self).contains("00:00:01,000 --> 00:00:02,500"))
        precondition(PortableTools.safeName("../a/b").contains("/") == false)
        precondition(PortableTools.protectedFolder(URL(fileURLWithPath:"/tmp/JW Library")))
        do { _ = try PortableTools.subtitle(Data("invalid".utf8)); fatalError("invalid accepted") } catch { }
        let link=try Catalog.parseFinder("https://www.jw.org/finder?wtlocale=F&lank=test-key",fallback:"E")
        precondition(link.0=="F" && link.1=="test-key")
        do { _=try Catalog.parseFinder("https://example.invalid/finder?lank=test",fallback:"F");fatalError("invalid link accepted") } catch { }
        precondition(Catalog.matches("Éducation complète","education complète"))
        let json=Data(#"{"guid":"qa","title":"Test","firstPublished":"2026-12-20","files":[{"modifiedDatetime":"2026-12-23"}]}"#.utf8)
        let m=try JSONDecoder().decode(Media.self,from:json)
        precondition(Catalog.inPeriod(m,since:"2026-12-22",kind:2) && !Catalog.inPeriod(m,since:"2026-12-22",kind:1))
        print("PASS Swift: finder, host rejection, accent-insensitive search, dates")
        precondition(PortableTools.csvField("=2+2")=="\"'=2+2\"")
        let csvJSON=Data(#"{"guid":"csv","title":"=Danger","languageAgnosticNaturalKey":"fixture","firstPublished":"2026-12-20","files":[{"modifiedDatetime":"2026-12-23","progressiveDownloadURL":"https://www.jw.org/fixture.mp4","filesize":3,"label":"720p","mimetype":"video/mp4","subtitled":false}]}"#.utf8)
        let csvMedia=try JSONDecoder().decode(Media.self,from:csvJSON)
        let csv=String(decoding:PortableTools.csv([csvMedia],lang:"F",quality:720,subtitled:false),as:UTF8.self)
        precondition(csv.contains("'=Danger") && csv.contains("lank=fixture"))
        let temp=FileManager.default.temporaryDirectory.appendingPathComponent("JWVD-qa-"+UUID().uuidString,isDirectory:true)
        try FileManager.default.createDirectory(at:temp,withIntermediateDirectories:false)
        defer {try? FileManager.default.removeItem(at:temp)}
        let source=temp.appendingPathComponent("test.csv"),destination=temp.appendingPathComponent("copies",isDirectory:true),protected=temp.appendingPathComponent("JW Library",isDirectory:true)
        try Data("fixture".utf8).write(to:source)
        try FileManager.default.createDirectory(at:destination,withIntermediateDirectories:false)
        try FileManager.default.createDirectory(at:protected,withIntermediateDirectories:false)
        let first=try PortableTools.exportCopies([source],to:destination)
        let second=try PortableTools.exportCopies([source],to:destination)
        precondition(first.0==1 && second.0==0 && second.1==1)
        let actual=try Data(contentsOf:destination.appendingPathComponent("test.csv"));precondition(actual==Data("fixture".utf8))
        do {_=try PortableTools.exportCopies([source],to:protected);fatalError("protected folder accepted")}catch{}
        let alias=temp.appendingPathComponent("alias")
        try FileManager.default.createSymbolicLink(at:alias,withDestinationURL:protected)
        do {_=try PortableTools.exportCopies([source],to:alias);fatalError("protected alias accepted")}catch{}
        print("PASS Swift CSV formula safety, metadata, copy, repeat no overwrite, protected folder and alias rejection")

        let root=try await Catalog.category("F","VideoOnDemand",audioDescriptions:false)
        precondition(!(root.subcategories ?? []).isEmpty && !(root.subcategories ?? []).contains(where:{$0.key=="VODAudioDescriptions"}))
        print("PASS Swift live root metadata; audiodescription disabled; no media fetched")
        print("PASS Swift: VTT conversion, safe filenames, protected folder, invalid VTT rejection")
    }
}
