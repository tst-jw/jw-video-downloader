import Foundation

@main struct ClassificationQA {
    static func main() throws {
        let categories=["Bible","Études"]
        let modes = try (0...4).map { try PortableTools.organizedFolders(categories,mode:$0,template:"{Catégorie}/{Année}/{Langue}/{Sous-catégorie}",lang:"F",published:"2026-12-25") }
        precondition(modes == [["Bible, Études"],["Bible","Études"],["Bible"],[],["Bible","2026","F","Études"]])
        let fallback = try PortableTools.organizedFolders([],mode:2,template:"",lang:"F",published:nil)
        precondition(fallback==["Autres vidéos"])
        do { _=try PortableTools.organizedFolders(categories,mode:4,template:"1/2/3/4/5/6/7/8/9",lang:"F",published:nil);fatalError("9 levels accepted") } catch {}
        let safe=try PortableTools.organizedFolders(["../a"],mode:4,template:"../{Catégorie}",lang:"F",published:nil)
        precondition(safe.allSatisfy{ $0 != ".." && !$0.contains("/") })
        let json=Data(#"{"progressiveDownloadURL":"https://www.jw.org/fixture-code.mp4","label":"720p","mimetype":"video/mp4"}"#.utf8)
        let f=try JSONDecoder().decode(VideoFile.self,from:json)
        precondition(PortableTools.organizedName("Titre",f,original:true,ext:"mp4")=="fixture-code.mp4")
        precondition(PortableTools.organizedName("Titre",f,original:false,ext:"srt")=="Titre (fixture-code).srt")
        print("PASS five layouts, templates, limits, original/title names")
        let fm=FileManager.default
        let temp=fm.temporaryDirectory.appendingPathComponent("JWVD-ClassificationQA-"+UUID().uuidString,isDirectory:true)
        try fm.createDirectory(at:temp,withIntermediateDirectories:false)
        defer {try? fm.removeItem(at:temp)}
        let source=temp.appendingPathComponent("source",isDirectory:true)
        let dest=temp.appendingPathComponent("dest",isDirectory:true)
        let nested=source.appendingPathComponent("Bible/Études",isDirectory:true)
        try fm.createDirectory(at:nested,withIntermediateDirectories:true)
        try fm.createDirectory(at:dest,withIntermediateDirectories:false)
        let file=nested.appendingPathComponent("fixture.mp4")
        let content=Data((0..<200000).map{UInt8($0%251)})
        try content.write(to:file)
        let first=try PortableTools.exportCopies([file],to:dest,relativeTo:source)
        precondition(first.0==1 && first.1==0)
        let final=dest.appendingPathComponent("Bible/Études/fixture.mp4")
        let original=try Data(contentsOf:final);precondition(original==content)
        let second=try PortableTools.exportCopies([file],to:dest,relativeTo:source)
        precondition(second.0==0 && second.1==1)
        let changed=Data("existing conflict".utf8);try changed.write(to:final)
        let third=try PortableTools.exportCopies([file],to:dest,relativeTo:source)
        precondition(third.0==0 && third.1==1)
        let conflict=try Data(contentsOf:final);precondition(conflict==changed)
        let sourceBytes=try Data(contentsOf:file);precondition(sourceBytes==content)
        let outside=try PortableTools.exportCopies([file],to:dest,relativeTo:temp.appendingPathComponent("other"))
        precondition(outside.0==0 && outside.1==1)
        let target2=temp.appendingPathComponent("dest2");try fm.createDirectory(at:target2,withIntermediateDirectories:false)
        let unwanted=temp.appendingPathComponent("unwanted");try fm.createDirectory(at:unwanted,withIntermediateDirectories:false)
        try fm.createSymbolicLink(at:target2.appendingPathComponent("Bible"),withDestinationURL:unwanted)
        let symlink=try PortableTools.exportCopies([file],to:target2,relativeTo:source)
        precondition(symlink.0==0 && symlink.1==1)
        let unwantedContents=try fm.contentsOfDirectory(atPath:unwanted.path);precondition(unwantedContents.isEmpty)
        let local=try fm.contentsOfDirectory(atPath:final.deletingLastPathComponent().path);precondition(!local.contains(where:{$0.hasSuffix(".partial")}))
        print("PASS nested SHA256 copy, source intact, duplicates/conflicts skipped, outside-root and symlink rejected, no temporary remnants")
    }
}
