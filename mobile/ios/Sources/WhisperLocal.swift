#if os(iOS) && !targetEnvironment(simulator)
import AVFoundation
import Foundation
enum WhisperLocal {
    static func modelURL() throws -> URL {
        let root=try FileManager.default.url(for:.applicationSupportDirectory,in:.userDomainMask,appropriateFor:nil,create:true).appendingPathComponent("JWVD-Whisper",isDirectory:true)
        try FileManager.default.createDirectory(at:root,withIntermediateDirectories:true)
        var r=root;var v=URLResourceValues();v.isExcludedFromBackup=true;try? r.setResourceValues(v)
        return root.appendingPathComponent("model.bin")
    }
    static func importModel(_ url:URL) throws {
        let access=url.startAccessingSecurityScopedResource();defer{if access{url.stopAccessingSecurityScopedResource()}}
        let fm=FileManager.default
        let info=try url.resourceValues(forKeys:[.isRegularFileKey,.fileSizeKey])
        guard info.isRegularFile==true,let n=info.fileSize,n>1_000_000,n<=160_000_000 else {throw Catalog.Failure(message:"Modèle Whisper tiny/base local requis (160 Mo maximum).")}
        let dst=try modelURL(),temp=dst.deletingLastPathComponent().appendingPathComponent(UUID().uuidString)
        defer {try? fm.removeItem(at:temp)}
        try fm.copyItem(at:url,to:temp)
        let h=try FileHandle(forReadingFrom:temp);defer{try? h.close()}
        guard try h.read(upToCount:4)==Data([0x6c,0x6d,0x67,0x67]) else {throw Catalog.Failure(message:"Modèle GGML Whisper non reconnu.")}
        if fm.fileExists(atPath:dst.path) {_=try fm.replaceItemAt(dst,withItemAt:temp)} else {try fm.moveItem(at:temp,to:dst)}
    }
    static func transcribe(_ url:URL,progress:Progress) async throws -> Data {
        let access=url.startAccessingSecurityScopedResource();defer{if access{url.stopAccessingSecurityScopedResource()}}
        let model=try modelURL()
        guard FileManager.default.fileExists(atPath:model.path) else {throw Catalog.Failure(message:"Importer d’abord un modèle Whisper.")}
        let audio: AVAudioFile
        do { audio=try AVAudioFile(forReading:url) }
        catch { throw Catalog.Failure(message:"Piste audio illisible ou codec non pris en charge.") }
        let format=audio.processingFormat
        let seconds=Double(audio.length)/format.sampleRate
        guard audio.length>0,seconds.isFinite,seconds>0,seconds<=900 else {throw Catalog.Failure(message:"Limite DEV : média de 15 minutes.")}
        guard let output=AVAudioFormat(commonFormat:.pcmFormatFloat32,sampleRate:16000,channels:1,interleaved:false) else {throw Catalog.Failure(message:"Format PCM indisponible.")}
        var pcm=Data()
        let maxBytes=16000*4*900
        func append(_ buffer:AVAudioPCMBuffer)throws {
            guard let samples=buffer.floatChannelData?[0] else {throw Catalog.Failure(message:"PCM invalide.")}
            let n=Int(buffer.frameLength)*MemoryLayout<Float>.size
            guard n>=0,pcm.count+n<=maxBytes else {throw Catalog.Failure(message:"Audio trop volumineux.")}
            if n>0 {pcm.append(Data(bytes:samples,count:n))}
        }
        if format.sampleRate==16000,format.channelCount==1,format.commonFormat == .pcmFormatFloat32 {
            guard let buffer=AVAudioPCMBuffer(pcmFormat:format,frameCapacity:4096) else {throw Catalog.Failure(message:"Tampon PCM indisponible.")}
            while audio.framePosition<audio.length {
                try Task.checkCancellation()
                if progress.isCancelled {throw CancellationError()}
                try audio.read(into:buffer,frameCount:AVAudioFrameCount(min(4096,audio.length-audio.framePosition)))
                if buffer.frameLength==0 {break}
                try append(buffer)
            }
        } else {
            guard let converter=AVAudioConverter(from:format,to:output),let out=AVAudioPCMBuffer(pcmFormat:output,frameCapacity:4096) else {throw Catalog.Failure(message:"Conversion audio non disponible.")}
            converter.downmix=true
            var readError:Error?
            var eof=false
            var idle=0
            loop: while true {
                try Task.checkCancellation()
                if progress.isCancelled {throw CancellationError()}
                var err:NSError?
                out.frameLength=0
                let state=converter.convert(to:out,error:&err){ count, status in
                    if progress.isCancelled || eof || readError != nil || audio.framePosition>=audio.length {status.pointee = .endOfStream;return nil}
                    guard let input=AVAudioPCMBuffer(pcmFormat:format,frameCapacity:AVAudioFrameCount(min(Int64(max(1,min(count,8192))),audio.length-audio.framePosition))) else {status.pointee = .endOfStream;return nil}
                    do {try audio.read(into:input,frameCount:input.frameCapacity)}
                    catch {readError=error;status.pointee = .endOfStream;return nil}
                    if input.frameLength==0 {eof=true;status.pointee = .endOfStream;return nil}
                    status.pointee = .haveData
                    return input
                }
                if let readError {throw readError}
                if let err {throw err}
                try append(out)
                if out.frameLength==0 {idle+=1}else{idle=0}
                switch state {
                case .endOfStream:break loop
                case .error:throw Catalog.Failure(message:"Conversion PCM échouée.")
                case .haveData,.inputRanDry:if idle>8 {throw Catalog.Failure(message:"Conversion PCM sans progression.")}
                @unknown default:throw Catalog.Failure(message:"État de conversion inattendu.")
                }
            }
        }
        guard !pcm.isEmpty else {throw Catalog.Failure(message:"Piste audio vide.")}
        try Task.checkCancellation()
        if progress.isCancelled {throw CancellationError()}
        guard let srt=JWVDWhisperSRT(model.path,pcm,progress) else {if progress.isCancelled {throw CancellationError()};throw Catalog.Failure(message:"Transcription Whisper vide ou en échec.")}
        return Data(srt.utf8)
    }
}
#endif
