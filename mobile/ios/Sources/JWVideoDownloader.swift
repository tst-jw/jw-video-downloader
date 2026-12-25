import SwiftUI
import UniformTypeIdentifiers
#if os(iOS)
import UIKit
#else
import AppKit
#endif

@main struct JWVideoDownloaderApp: App {
    var body: some Scene { WindowGroup { ContentView() } }
}

struct ContentView: View {
    @State private var languages = [Language(code:"F",name:"Français"),Language(code:"E",name:"English"),Language(code:"S",name:"Español"),Language(code:"O",name:"Nederlands")]
    @AppStorage("jwvd.lang") private var lang = "F"
    @AppStorage("jwvd.quality") private var quality = 720
    @AppStorage("jwvd.subtitled") private var subtitled = false
    @AppStorage("jwvd.audioDescriptions") private var audioDescriptions = false
    @AppStorage("jwvd.layout") private var layout = 3
    @AppStorage("jwvd.layoutTemplate") private var layoutTemplate = "{Catégorie}/{Année}"
    @AppStorage("jwvd.originalNames") private var originalNames = false
    @State private var selectedPaths:[String:[String]] = [:]
    @AppStorage("jwvd.keepLocalCopies") private var keepLocalCopies=false
    @State private var vaultActive:[LocalVault.Item]=[]
    @State private var vaultTrash:[LocalVault.Item]=[]
    @State private var globalQuery = ""
    @State private var finderInput = ""
    @FocusState private var finderFocused: Bool
    @State private var finderSwitch = false
    @State private var newsDays = 30
    @State private var newsKind = 0
    @State private var path: [CategoryLink] = []
    @State private var category: Category?
    @State private var selected:[String:Media] = [:]
    @State private var query = ""
    @State private var busy = false
    @State private var status = "Sélectionnez une langue pour commencer."
    @State private var exportURLs: [URL] = []
    @State private var exportFolder: URL?
    @State private var showingExport = false
    @State private var exportInProgress = false
    @AppStorage("jwvd.journal") private var journal = ""
    @State private var activeTask: Task<Void,Never>?
    @State private var showingLocalImport=false
    @State private var localMode=0
    private var filtered:[Media] {
        (category?.media ?? []).filter { query.isEmpty || ($0.title ?? "").range(of:query,options:[.caseInsensitive,.diacriticInsensitive]) != nil }
    }
    var body: some View {
        NavigationStack {
            List {
                Section("Catalogue") {
                    Picker("Langue",selection:$lang) {
                        ForEach(languages) { Text($0.name+" ["+$0.code+"]").tag($0.code) }
                    }
                    Button("Actualiser les langues") { work { languages = try await Catalog.languages(); status = "\(languages.count) langues" } }
                    Picker("Qualité",selection:$quality) {
                        ForEach([240,360,480,720,1080],id:\.self) { Text("\($0)p").tag($0) }
                        Text("Meilleure").tag(Int.max)
                    }
                    Toggle("Sous-titres incrustés préférés",isOn:$subtitled)
                    Toggle("Audiodescription",isOn:$audioDescriptions).accessibilityIdentifier("jwvd.audioDescriptions")
                    Button("Ouvrir le catalogue") { browse([CategoryLink(key:"VideoOnDemand",name:"Vidéos",tags:nil)]) }
                }.disabled(busy || showingExport)
                Section("Rechercher et nouveautés") {
                    TextField("Recherche dans tout le catalogue",text:$globalQuery)
                    Button("Rechercher") { search(news:false) }.disabled(globalQuery.trimmingCharacters(in:.whitespacesAndNewlines).isEmpty)
                    Picker("Période",selection:$newsDays) { ForEach([7,30,90,365],id:\.self) { Text("\($0) jours").tag($0) } }
                    Picker("Type",selection:$newsKind) { Text("Tout").tag(0);Text("Nouveautés").tag(1);Text("Mises à jour").tag(2) }
                    Button("Afficher les nouveautés") { search(news:true) }
                    TextField("Lien vidéo JW.org",text:$finderInput)
                        .focused($finderFocused).submitLabel(.done).onSubmit { finderFocused=false }
                        .accessibilityIdentifier("jwvd.finderInput")
                    Button("Ouvrir le lien") { finderFocused=false; openFinder() }.disabled(finderInput.isEmpty)
                        .accessibilityIdentifier("jwvd.openFinder")
                }.disabled(busy || showingExport)
                Section("Sélection") {
                    TextField("Filtrer les vidéos",text:$query)
                    Text("\(selected.count) vidéo(s) sélectionnée(s)")
                    Button("Télécharger la sélection") { transfer(Array(selected.values),subtitlesOnly:false) }.disabled(selected.isEmpty || busy || showingExport)
                    Button("Sous-titres de la sélection") { transfer(Array(selected.values),subtitlesOnly:true) }.disabled(selected.isEmpty || busy || showingExport)
                    Button("Tout sélectionner dans la liste") { for m in filtered { selected[m.id]=m; selectedPaths[m.id]=currentCategoryPath } }.disabled(busy || showingExport || filtered.isEmpty)
                    Button("Exporter la liste CSV") { exportCSV() }.disabled(busy || showingExport || (selected.isEmpty && filtered.isEmpty))
                    Button("Effacer la sélection") { selected.removeAll();selectedPaths.removeAll() }.disabled(busy || showingExport)
                }
                Section("Classement des téléchargements") {
                    Picker("Dossiers",selection:$layout) {
                        Text("Catégorie, sous-catégorie").tag(0)
                        Text("Dossiers imbriqués").tag(1)
                        Text("Catégorie seule").tag(2)
                        Text("Sans sous-dossier").tag(3)
                        Text("Modèle personnalisé").tag(4)
                    }
                    if layout==4 {TextField("Modèle de classement",text:$layoutTemplate)}
                    Toggle("Conserver le nom d’origine",isOn:$originalNames)
                }.disabled(busy || showingExport)
                Section("Outils locaux") {
                    Button("Analyser un dossier (lecture seule)") {localMode=0;showingLocalImport=true}
                    Button("Sous-titres vers Word") {localMode=1;showingLocalImport=true}
                    Button("Sous-titres vers PDF") {localMode=2;showingLocalImport=true}
                    #if os(iOS) && !targetEnvironment(simulator)
                    Button("Importer un modèle Whisper") {localMode=3;showingLocalImport=true}
                    Button("Transcrire un média local (Whisper DEV)") {localMode=4;showingLocalImport=true}
                    #endif

                }.disabled(busy || showingExport)
                Section("Copies locales privées et corbeille") {
                    Toggle("Conserver une copie locale des téléchargements",isOn:$keepLocalCopies)
                    Button("Actualiser les copies locales") { refreshVault() }
                    ForEach(vaultActive) { item in
                        VStack(alignment:.leading) {
                            Text(item.name)
                            Button("Mettre la copie locale en corbeille") { moveVault(item.id,toTrash:true) }
                        }
                    }
                    ForEach(vaultTrash) { item in
                        VStack(alignment:.leading) {
                            Text(item.name)
                            Button("Restaurer la copie locale") { moveVault(item.id,toTrash:false) }
                        }
                    }
                }.disabled(busy || showingExport)
                Section("Activités") {
                    if !journal.isEmpty { Text(journal).font(.caption).lineLimit(5); Button("Exporter le journal") { exportText(Data(journal.utf8),name:"JW-Video-Downloader-journal.txt") }.disabled(busy || showingExport) }
                    if busy { ProgressView(); Button("Arrêter") { activeTask?.cancel() } }
                    Text(status).foregroundStyle(.secondary).accessibilityIdentifier("jwvd.status")
                }
                if let category {
                    Section(category.name ?? "Vidéos") {
                        if path.count>1 { Button("‹ Catégorie précédente") { browse(Array(path.dropLast())) } }
                        ForEach(category.subcategories ?? []) { item in Button(item.name) { browse(path+[item]) } }
                        ForEach(filtered) { media in
                            if let file = media.pick(quality,subtitled:subtitled) {
                                VStack(alignment:.leading,spacing:4) {
                                    Toggle(isOn:Binding(get:{selected[media.id] != nil},set:{ flag in if flag { selected[media.id]=media;selectedPaths[media.id]=currentCategoryPath } else { selected.removeValue(forKey:media.id);selectedPaths.removeValue(forKey:media.id) }})) {
                                        Text(media.title ?? "Vidéo")
                                    }
                                    Text((file.label ?? "")+" · "+String(format:"%.1f Mo",Double(file.filesize ?? 0)/1_000_000)).font(.caption).foregroundStyle(.secondary)
                                    HStack {
                                        Button("MP4") { transfer([media],subtitlesOnly:false) }.buttonStyle(.borderless)
                                        if Catalog.trusted(file.subtitles?.url) != nil { Button("SRT") { transfer([media],subtitlesOnly:true) }.buttonStyle(.borderless) }
                                        if let key=media.languageAgnosticNaturalKey,let link=Catalog.finder(lang,key) { ShareLink(item:link) { Text("Lien") } }
                                    }
                                }
                            }
                        }
                    }.disabled(busy || showingExport)
                }
            }.navigationTitle("JW Video Downloader")
            .onChange(of:lang) { _ in if finderSwitch { finderSwitch=false } else { selected.removeAll();selectedPaths.removeAll(); category=nil; path=[]; query="" } }
        }
        .fileImporter(isPresented:$showingLocalImport,allowedContentTypes:localImportTypes,allowsMultipleSelection:false) { result in
            switch result {
            case .success(let urls):if let url=urls.first{importLocal(url)}
            case .failure(let error):status=error.localizedDescription
            }
        }
        #if os(iOS)
        .sheet(isPresented:$showingExport,onDismiss:{if !exportInProgress { cleanup() }}) {
            if !exportURLs.isEmpty { ExportSheet(onChoose:saveIOS,onCancel:{showingExport=false}) }
        }
        #endif
    }
    @MainActor private func work(_ task: @escaping @MainActor () async throws -> Void) {
        guard !busy else { return }
        busy = true; status = "Chargement…"
        activeTask = Task { @MainActor in
            defer { busy = false; activeTask=nil; record(status) }
            do { try await task() }
            catch is CancellationError { status = "Opération interrompue."; cleanup() }
            catch { status = error.localizedDescription; cleanup() }
        }
    }
    private func browse(_ newPath:[CategoryLink]) {
        guard let key = newPath.last?.key else { return }
        work {
            category = try await Catalog.category(lang,key,audioDescriptions:audioDescriptions)
            path = newPath; query=""
            status = "\(category?.subcategories?.count ?? 0) catégories · \(category?.media?.count ?? 0) vidéos"
        }
    }
    private func search(news:Bool) {
        let text=globalQuery,chosen=lang,ad=audioDescriptions,days=newsDays,kind=newsKind
        work {
            let list=try await Catalog.index(chosen,audioDescriptions:ad)
            let date=ISO8601DateFormatter().string(from:Date().addingTimeInterval(-Double(days)*86400))
            let since=String(date.prefix(10))
            let hits=list.filter{news ? Catalog.inPeriod($0,since:since,kind:kind) : Catalog.matches($0.title ?? "",text)}
            category=Category(name:news ? "Nouveautés" : "Recherche",subcategories:[],media:hits);path=[];query=""
            status="\(hits.count) résultat(s)"
        }
    }
    private func openFinder() {
        let input=finderInput
        work {
            let (l,k)=try Catalog.parseFinder(input,fallback:lang)
            let items=try await Catalog.direct(l,k)
            if l != lang { selected.removeAll();selectedPaths.removeAll();finderSwitch=true;lang=l }
            category=Category(name:"Lien JW.org",subcategories:[],media:items);path=[];query=""
            status="\(items.count) vidéo(s)"
        }
    }
    private var currentCategoryPath:[String] {
        Array(path.dropFirst()).map(\.name)
    }
    private func transfer(_ list:[Media],subtitlesOnly:Bool) {
        let chosenQuality=quality, chosenSub=subtitled
        let chosenLayout=layout, template=layoutTemplate, original=originalNames, chosenLang=lang
        let paths=selectedPaths, fallback=currentCategoryPath, keep=keepLocalCopies
        work {
            cleanup()
            let folder=FileManager.default.temporaryDirectory.appendingPathComponent("JWVD-"+UUID().uuidString,isDirectory:true)
            try FileManager.default.createDirectory(at:folder,withIntermediateDirectories:false)
            exportFolder=folder
            var names=Set<String>(), failures=0,localFailures=0
            for (i,media) in list.enumerated() {
                try Task.checkCancellation()
                status="\(i+1)/\(list.count) · "+(media.title ?? "Vidéo")
                guard let file=media.pick(chosenQuality,subtitled:chosenSub) else { failures+=1; continue }
                let filename=PortableTools.organizedName(media.title ?? "Vidéo",file,original:original,ext:subtitlesOnly ? "srt":"mp4")
                let folders=try PortableTools.organizedFolders(paths[media.id] ?? fallback,mode:chosenLayout,template:template,lang:chosenLang,published:media.firstPublished)
                let key=(folders+[filename]).joined(separator:"/").lowercased()
                guard names.insert(key).inserted else { failures+=1; continue }
                let parent=folders.reduce(folder){$0.appendingPathComponent($1,isDirectory:true)}
                try FileManager.default.createDirectory(at:parent,withIntermediateDirectories:true)
                let dest=parent.appendingPathComponent(filename)
                do {
                    if subtitlesOnly { let data=try await Catalog.subtitle(file); try data.write(to:dest,options:.withoutOverwriting) }
                    else { let temp=try await Catalog.download(file); defer{try? FileManager.default.removeItem(at:temp)}; try FileManager.default.moveItem(at:temp,to:dest) }
                    exportURLs.append(dest)
                    if keep && !subtitlesOnly {
                        let job=Task.detached {try LocalVault.store(dest,root:LocalVault.root())}
                        do {try await withTaskCancellationHandler(operation:{try await job.value},onCancel:{job.cancel()})}
                        catch is CancellationError {throw CancellationError()} catch {localFailures+=1}
                    }
                } catch is CancellationError { throw CancellationError() } catch { failures+=1 }
            }
            guard !exportURLs.isEmpty else { throw Catalog.Failure(message:"Aucun fichier disponible; \(failures) échec(s).") }
            status="\(exportURLs.count) fichier(s) prêt(s), \(failures) ignoré(s)/échec(s)."+(localFailures>0 ? " \(localFailures) copie(s) locale(s) non enregistrée(s)." : "")
            #if os(iOS)
            showingExport=true
            #else
            saveMac()
            #endif
        }
    }
    private func refreshVault() {
        work {
            let root=try LocalVault.root()
            vaultActive=try LocalVault.list(root,trash:false)
            vaultTrash=try LocalVault.list(root,trash:true)
            status="\(vaultActive.count) copie(s) locale(s), \(vaultTrash.count) en corbeille."
        }
    }
    private func moveVault(_ id:UUID,toTrash:Bool) {
        work {
            let job=Task.detached {try LocalVault.move(id,root:LocalVault.root(),toTrash:toTrash)}
            try await withTaskCancellationHandler(operation:{try await job.value},onCancel:{job.cancel()})
            let root=try LocalVault.root()
            vaultActive=try LocalVault.list(root,trash:false);vaultTrash=try LocalVault.list(root,trash:true)
            status=toTrash ? "Copie locale mise en corbeille." : "Copie locale restaurée."
        }
    }
    private func record(_ message:String) {
        let timestamp=ISO8601DateFormatter().string(from:Date())
        journal=String((timestamp+" — "+message+"\n"+journal).prefix(24000))
    }
    private func exportCSV() {
        let list=selected.isEmpty ? filtered : Array(selected.values)
        exportText(PortableTools.csv(list,lang:lang,quality:quality,subtitled:subtitled),name:"JW-Video-Downloader-"+lang+".csv")
    }
    private func exportText(_ data:Data,name:String) {
        work {try prepareExport(data,name:name)}
    }
    private func prepareExport(_ data:Data,name:String)throws {
        cleanup()
        let folder=FileManager.default.temporaryDirectory.appendingPathComponent("JWVD-"+UUID().uuidString,isDirectory:true)
        try FileManager.default.createDirectory(at:folder,withIntermediateDirectories:false)
        exportFolder=folder
        let dest=folder.appendingPathComponent(name);try data.write(to:dest,options:.withoutOverwriting);exportURLs=[dest]
        status="Export prêt."
        #if os(iOS)
        showingExport=true
        #else
        saveMac()
        #endif
    }
    private var localImportTypes:[UTType] {
        switch localMode {
        case 0:return [.folder]
        case 3:return [.data]
        case 4:return [.audio,.movie]
        default:return [.plainText,UTType(filenameExtension:"srt") ?? .plainText,UTType(filenameExtension:"vtt") ?? .plainText]
        }
    }
    private func importLocal(_ url:URL) {
        #if os(iOS) && !targetEnvironment(simulator)
        if localMode==3 {
            work {
                let j=Task.detached{try WhisperLocal.importModel(url)}
                try await j.value;status="Modèle Whisper importé."
            }
            return
        }
        if localMode==4 {
            work {
                let progress=Progress(totalUnitCount:100)
                let j=Task.detached{try await WhisperLocal.transcribe(url,progress:progress)}
                let data=try await withTaskCancellationHandler(operation:{try await j.value},onCancel:{progress.cancel();j.cancel()})
                try prepareExport(data,name:PortableTools.safeName(url.deletingPathExtension().lastPathComponent)+".srt")
            }
            return
        }
        #endif

        let mode=localMode,known=Array(selected.values)+(category?.media ?? [])
        work {
            let job=Task.detached { () throws -> (Data,String) in
                let access=url.startAccessingSecurityScopedResource()
                defer {if access {url.stopAccessingSecurityScopedResource()}}
                if mode==0 {
                    let result=try LocalTools.scan(url,media:known)
                    return (result.data,"Analyse-dossier.csv")
                }
                let info=try url.resourceValues(forKeys:[.fileSizeKey])
                guard (info.fileSize ?? Int.max)<=16*1024*1024 else {throw Catalog.Failure(message:"Fichier trop volumineux")}
                let text=try LocalTools.transcript(Data(contentsOf:url))
                let name=PortableTools.safeName(url.deletingPathExtension().lastPathComponent)
                return mode==1 ? (LocalTools.word(text),name+".docx") : (try LocalTools.pdf(text),name+".pdf")
            }
            let result=try await withTaskCancellationHandler(operation:{try await job.value},onCancel:{job.cancel()})
            try prepareExport(result.0,name:result.1)
        }
    }
    #if os(iOS)
    private func saveIOS(_ target:URL) {
        let files=exportURLs, root=exportFolder
        exportInProgress=true;showingExport=false;busy=true
        Task { @MainActor in
            defer { cleanup();exportInProgress=false;busy=false;record(status) }
            do {
                let r=try await Task.detached {
                    let access=target.startAccessingSecurityScopedResource()
                    defer{if access{target.stopAccessingSecurityScopedResource()}}
                    return try PortableTools.exportCopies(files,to:target,relativeTo:root)
                }.value
                status="\(r.0) enregistré(s), \(r.1) ignoré(s)/échec(s). Aucun fichier écrasé."
            }catch{status=error.localizedDescription}
        }
    }
    #endif
    private func cleanup() {
        if let exportFolder { try? FileManager.default.removeItem(at:exportFolder) }
        exportFolder=nil; exportURLs=[]
    }
    #if os(macOS)
    private func saveMac() {
        let panel=NSOpenPanel();panel.canChooseDirectories=true;panel.canChooseFiles=false;panel.allowsMultipleSelection=false
        if panel.runModal() == .OK, let target=panel.url, !PortableTools.protectedFolder(target) {
            do {let r=try PortableTools.exportCopies(exportURLs,to:target,relativeTo:exportFolder);status="\(r.0) fichier(s) enregistré(s), \(r.1) ignoré(s)/échec(s). Aucun fichier écrasé."}catch{status=error.localizedDescription}
        } else { status="Destination annulée ou protégée." }
        cleanup()
    }
    #endif
}

#if os(iOS)
struct ExportSheet: UIViewControllerRepresentable {
    let onChoose:(URL)->Void
    let onCancel:()->Void
    func makeCoordinator()->Coordinator {Coordinator(parent:self)}
    func makeUIViewController(context: Context) -> UIDocumentPickerViewController {
        let picker=UIDocumentPickerViewController(forOpeningContentTypes:[.folder],asCopy:false)
        picker.allowsMultipleSelection=false;picker.delegate=context.coordinator;return picker
    }
    func updateUIViewController(_ uiViewController: UIDocumentPickerViewController, context: Context) {}
    final class Coordinator:NSObject,UIDocumentPickerDelegate {
        let parent:ExportSheet
        init(parent:ExportSheet){self.parent=parent}
        func documentPicker(_ controller:UIDocumentPickerViewController,didPickDocumentsAt urls:[URL]){if let first=urls.first{parent.onChoose(first)}else{parent.onCancel()}}
        func documentPickerWasCancelled(_ controller:UIDocumentPickerViewController){parent.onCancel()}
    }
}
#endif
