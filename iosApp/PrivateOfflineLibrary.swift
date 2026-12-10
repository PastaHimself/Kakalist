// Caller-selected WAVs only. No bookmarks, remote URLs, source names or account identifiers.
import AVFoundation
import CryptoKit
import Foundation
import Shared
import SwiftUI
import UniformTypeIdentifiers

enum PrivateOfflineFiles {
    enum Failure: Error { case invalid }
    static func copy(_ urls: [URL]) throws -> String {
        let fm = FileManager.default
        guard (1...48).contains(urls.count) else { throw Failure.invalid }
        var root = try fm.url(for: .applicationSupportDirectory, in: .userDomainMask,
                              appropriateFor: nil, create: true).appendingPathComponent("kakalist-offline-v1", isDirectory: true)
        let media = root.appendingPathComponent("media", isDirectory: true)
        for dir in [root, media] {
            try fm.createDirectory(at: dir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
            guard try dir.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink != true else { throw Failure.invalid }
            try fm.setAttributes([.posixPermissions: 0o700], ofItemAtPath: dir.path)
        }
        var props = URLResourceValues(); props.isExcludedFromBackup = true; try root.setResourceValues(props)
        let existing = try fm.contentsOfDirectory(at: media, includingPropertiesForKeys: [.fileSizeKey, .isRegularFileKey, .isSymbolicLinkKey])
        guard existing.count < 512 else { throw Failure.invalid }
        var alreadyStored = 0
        for item in existing {
            let attributes = try item.resourceValues(forKeys: [.fileSizeKey, .isRegularFileKey, .isSymbolicLinkKey])
            guard attributes.isRegularFile == true, attributes.isSymbolicLink != true,
                  let bytes = attributes.fileSize, bytes >= 0, bytes <= 128 * 1024 * 1024 - alreadyStored
                else { throw Failure.invalid }
            alreadyStored += bytes
        }
        var names = [String](), made = [URL](), total = 0
        func privateTemp() throws -> URL {
            let url = media.appendingPathComponent(UUID().uuidString + ".stage")
            guard fm.createFile(atPath: url.path, contents: nil, attributes: [.posixPermissions: 0o600]) else { throw Failure.invalid }
            return url
        }
        do {
            for url in urls {
                guard url.isFileURL else { throw Failure.invalid }
                let grant = url.startAccessingSecurityScopedResource()
                defer { if grant { url.stopAccessingSecurityScopedResource() } }
                let meta = try url.resourceValues(forKeys: [.isRegularFileKey,.isSymbolicLinkKey])
                guard meta.isRegularFile == true, meta.isSymbolicLink != true else { throw Failure.invalid }
                let tmp = try privateTemp(); defer { try? fm.removeItem(at: tmp) }
                let input = try FileHandle(forReadingFrom: url); defer { try? input.close() }
                let out = try FileHandle(forWritingTo: tmp); defer { try? out.close() }
                var size = 0, header = Data(), hash = SHA256()
                while let buf = try input.read(upToCount: 65536), !buf.isEmpty {
                    size += buf.count; total += buf.count
                    guard size <= 32 * 1024 * 1024, total <= 128 * 1024 * 1024 else { throw Failure.invalid }
                    if header.count < 12 { header.append(contentsOf: buf.prefix(12-header.count)) }
                    hash.update(data: buf); try out.write(contentsOf: buf)
                }
                guard size >= 44, header.prefix(4) == Data("RIFF".utf8), header.suffix(4) == Data("WAVE".utf8) else { throw Failure.invalid }
                try out.synchronize()
                let name = hash.finalize().map { String(format: "%02x", $0) }.joined() + ".wav"
                let target = media.appendingPathComponent(name)
                if !fm.fileExists(atPath: target.path) {
                    guard size <= 128 * 1024 * 1024 - alreadyStored, existing.count + made.count + 2 <= 512 else { throw Failure.invalid }
                    try fm.moveItem(at: tmp, to: target); made.append(target); alreadyStored += size
                }
                names.append(name)
            }
            let manifest = UUID().uuidString.replacingOccurrences(of: "-", with: "").lowercased() + ".m3u"
            let tmp = try privateTemp(); defer { try? fm.removeItem(at: tmp) }
            let output = try FileHandle(forWritingTo: tmp); defer { try? output.close() }
            let payload = Data((names.joined(separator: "\n")+"\n").utf8)
            guard payload.count <= 128 * 1024 * 1024 - alreadyStored else { throw Failure.invalid }
            try output.write(contentsOf: payload); try output.synchronize()
            try fm.moveItem(at: tmp, to: media.appendingPathComponent(manifest))
            return manifest
        } catch {
            for url in made { try? fm.removeItem(at: url) }; throw error
        }
    }
}
private let privateImportQueue = DispatchQueue(label: "kakalist.private.wav.import")
struct PrivateOfflineLibraryView: View {
    @Environment(\.dismiss) private var dismiss
    @State private var browsing = false
    @State private var picking = false
    @State private var note = "Files are copied to this app only."
    @State private var busy = false
    var body: some View {
        VStack(spacing: 16) {
            Text("Private offline music").font(.headline)
            Text(note)
            TimelineView(.periodic(from: .now, by: 0.5)) { _ in
                Text(IosRustOfflineBridge.shared.status).font(.subheadline)
            }
            Button("Browse saved offline sets") { browsing=true }.accessibilityIdentifier("rust-offline-browse").disabled(busy)
            Button("Copy WAV files and play") { picking = true }.disabled(busy)
            Button("Resume saved queue") { IosRustOfflineBridge.shared.resume(); note = "The saved queue keeps its last confirmed pause state." }.disabled(busy)
            Button("Done") { dismiss() }.disabled(busy)
        }.padding().interactiveDismissDisabled(busy)
        .sheet(isPresented: $browsing) { SavedOfflineSetsView() }
        .fileImporter(isPresented: $picking, allowedContentTypes: [.wav], allowsMultipleSelection: true) { result in
            guard case .success(let urls) = result, !urls.isEmpty else { return }
            busy = true; note = "Copying selected files…"
            privateImportQueue.async {
                let name = try? PrivateOfflineFiles.copy(urls)
                DispatchQueue.main.async {
                    busy = false
                    guard let name else { note = "Import failed. Select up to 48 WAV files (32 MiB each, 128 MiB total)."; return }
                    IosRustOfflineBridge.shared.start(manifest: name, index: 0); note = "Close this sheet to use the normal player controls."
                }
            }
        }
    }
}

// Only private ordinal descriptions cross into SwiftUI, never paths or account identifiers.
private struct SavedOfflineSetsView: View {
    @Environment(\.dismiss) private var dismiss
    @State private var cards: [IosOfflineCard]=[]
    @State private var rows: [IosOfflineRow]=[]
    @State private var selected: String?
    @State private var more=false
    @State private var busy=false
    @State private var message=""
    private func page(_ after:String){
        busy=true
        privateImportQueue.async {
            let page=IosRustOfflineBridge.shared.savedSets(after:after)
            DispatchQueue.main.async {busy=false
                guard let page else {message="Could not read saved sets.";return}
                cards=page.cards;more=page.more;selected=nil;rows=[]
                message=cards.isEmpty ? "No saved offline sets." : "Choose a set."
            }
        }
    }
    private func open(_ id:String){
        busy=true
        privateImportQueue.async {
            let preview=IosRustOfflineBridge.shared.savedRows(id:id)
            DispatchQueue.main.async {busy=false
                guard let preview else {message="This set is unavailable.";return}
                selected=id;rows=preview;message="Choose an occurrence to play."
            }
        }
    }
    var body:some View{
        VStack{
            Text("Saved offline sets").font(.headline); Text(message)
            if let selected {
                List(rows,id:\.occurrence){row in
                    Button("Track "+String(row.occurrence+1)+(row.sameAs==row.occurrence ? "" : " · same audio as track "+String(row.sameAs+1))+(row.ready ? "" : " · missing")){
                        if IosRustOfflineBridge.shared.playSaved(id:selected,index:row.occurrence){dismiss()}else{message="This occurrence is unavailable."}
                    }.accessibilityIdentifier("rust-offline-track-"+String(row.occurrence)).disabled(!row.ready||busy)
                }
                Button("Back to sets"){self.selected=nil;rows=[];message="Choose a set."}
            } else {
                List(cards,id:\.id){card in Button("Set "+String(card.id.prefix(8))+" · "+String(card.count)+" tracks"){open(card.id)}.disabled(busy)}
                if more,let cursor=cards.last?.id{Button("Next 24 sets"){page(cursor)}.disabled(busy)}
                Button("First page"){page("")}.disabled(busy)
            }
            Button("Done"){dismiss()}
        }.padding().onAppear{page("")}
    }
}

#if DEBUG && targetEnvironment(simulator)
// Four fixed phases only, no user-path argument and no production entry point.
enum OfflineFixtureDiagnostics {
    static var phase: String? {
        let prefix = "--kakalist-offline-proof="
        guard let arg = ProcessInfo.processInfo.arguments.first(where: { $0.hasPrefix(prefix) }) else { return nil }
        let p = String(arg.dropFirst(prefix.count))
        return ["save","restore","browse","interrupt"].contains(p) ? p : nil
    }
    static func stage(_ step: String) {
        guard let phase,
              let docs = try? FileManager.default.url(for: .documentDirectory, in: .userDomainMask,
                                                       appropriateFor: nil, create: true) else { return }
        // Only constant status names, never URLs, track names, tokens or exception text.
        try? Data(step.utf8).write(to: docs.appendingPathComponent("rust-offline-" + phase + ".stage"), options: .atomic)
    }
}
// Disposable CI simulator only; never accepts a file, account, URL or command from a caller.
@MainActor
enum PrivateOfflineSimulatorProof {
    private static var begun = false
    static func run() async {
        guard !begun, let phase = OfflineFixtureDiagnostics.phase else { return }
        OfflineFixtureDiagnostics.stage("view-task")
        begun = true
        let fm = FileManager.default
        guard let docs = fm.urls(for: .documentDirectory, in: .userDomainMask).first else { return }
        let bridge = IosRustOfflineBridge.shared
        func waitFor(_ test: () -> Bool) async throws {
            for _ in 0..<180 {
                if test() { return }; try await Task.sleep(nanoseconds: 200_000_000)
            }
            throw PrivateOfflineFiles.Failure.invalid
        }
        do {
            try await waitFor { bridge.ready }
            OfflineFixtureDiagnostics.stage("controller-ready")
            if phase == "save" {
                let file = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString + ".wav")
                let format = AVAudioFormat(standardFormatWithSampleRate: 16000, channels: 1)!
                let count = AVAudioFrameCount(16000 * 16)
                let buf = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: count)!
                buf.frameLength = count
                for n in 0..<Int(count) { buf.floatChannelData![0][n] = Float(sin(Double(n)*0.13)*0.25) }
                do {
                    let wav = try AVAudioFile(forWriting: file, settings: [AVFormatIDKey:kAudioFormatLinearPCM, AVSampleRateKey:16000, AVNumberOfChannelsKey:1, AVLinearPCMBitDepthKey:16, AVLinearPCMIsFloatKey:false, AVLinearPCMIsBigEndianKey:false])
                    try wav.write(from: buf)
                }
                OfflineFixtureDiagnostics.stage("wave-written")
                let name = try PrivateOfflineFiles.copy([file,file,file]); try fm.removeItem(at: file)
                OfflineFixtureDiagnostics.stage("private-copy")
                bridge.start(manifest: name, index: 2)
                OfflineFixtureDiagnostics.stage("start-returned")
                try await waitFor { bridge.index == 2 && !bridge.paused && bridge.position > 500 }
                OfflineFixtureDiagnostics.stage("play-progressed")
                bridge.pauseOrContinue(); try await waitFor { bridge.paused }
                bridge.seek(position: 3000)
                try await waitFor { bridge.paused && abs(bridge.position-3000) <= 100 }
                // A save marker alone is insufficient: host separately parses and checks the durable cursor.
            } else if phase == "restore" {
                guard bridge.index == -1, bridge.status == "Idle" else { throw PrivateOfflineFiles.Failure.invalid }
                bridge.resume()
                try await waitFor { bridge.index == 2 && bridge.paused && abs(bridge.position-3000) <= 100 }
                bridge.pauseOrContinue()
                try await waitFor { !bridge.paused && bridge.position > 3600 }
            } else if phase == "browse" {
                guard bridge.index == -1, bridge.status == "Idle",
                      let page=bridge.savedSets(after:""),let card=page.cards.first(where:{$0.count==3}),
                      let rows=bridge.savedRows(id:card.id),rows.count==3,rows[1].sameAs==0,rows[1].ready,
                      bridge.index == -1,bridge.status == "Idle",
                      bridge.playSaved(id:card.id,index:1) else {throw PrivateOfflineFiles.Failure.invalid}
                try await waitFor {bridge.index==1 && !bridge.paused && bridge.position>500}
                guard !bridge.playSaved(id:String(repeating:"f",count:64),index:1) else{throw PrivateOfflineFiles.Failure.invalid}
                let prior=bridge.position
                try await waitFor {bridge.index==1 && !bridge.paused && bridge.position>prior+250}
            } else {
                // Stimulate the real original notification observers. The simulator is not a physical
                // headset, phone call or Bluetooth route: no claim about the OS generating these events.
                let session=AVAudioSession.sharedInstance()
                let center=NotificationCenter.default
                func interrupt(_ kind:AVAudioSession.InterruptionType,_ mayResume:Bool=false){
                    center.post(name:AVAudioSession.interruptionNotification,object:session,userInfo:[
                        AVAudioSessionInterruptionTypeKey:NSNumber(value:kind.rawValue),
                        AVAudioSessionInterruptionOptionKey:NSNumber(value:mayResume ? AVAudioSession.InterruptionOptions.shouldResume.rawValue : 0)
                    ])
                }
                func assertPaused() async throws{
                    try await waitFor { bridge.index==1 && bridge.paused }
                    let held=bridge.position
                    try await Task.sleep(nanoseconds:700_000_000)
                    guard bridge.index==1, bridge.paused, abs(bridge.position-held)<250 else {throw PrivateOfflineFiles.Failure.invalid}
                }
                guard bridge.index == -1, bridge.status == "Idle",
                      let page=bridge.savedSets(after:""),let card=page.cards.first(where:{$0.count==3}),
                      bridge.playSaved(id:card.id,index:1) else {throw PrivateOfflineFiles.Failure.invalid}
                try await waitFor {bridge.index==1 && !bridge.paused && bridge.position>500}
                interrupt(.began);try await assertPaused()
                interrupt(.ended);try await assertPaused()
                bridge.pauseOrContinue();try await waitFor {bridge.index==1 && !bridge.paused}
                interrupt(.began);try await assertPaused()
                let before=bridge.position;interrupt(.ended,true)
                try await waitFor {bridge.index==1 && !bridge.paused && bridge.position>before+300}
                interrupt(.began);try await assertPaused()
                center.post(name:AVAudioSession.routeChangeNotification,object:session,userInfo:[
                    AVAudioSessionRouteChangeReasonKey:NSNumber(value:AVAudioSession.RouteChangeReason.oldDeviceUnavailable.rawValue)
                ])
                interrupt(.ended,true);try await assertPaused()
            }
            try Data("\(phase) \(bridge.index) \(bridge.position) \(bridge.paused)".utf8)
                .write(to: docs.appendingPathComponent("rust-offline-\(phase).ok"), options: .atomic)
        } catch {
            try? Data("private offline proof failed: \(bridge.status)".utf8)
                .write(to: docs.appendingPathComponent("rust-offline-\(phase).failed"), options: .atomic)
        }
    }
}
#endif
