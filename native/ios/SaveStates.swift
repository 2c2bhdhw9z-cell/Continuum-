// Continuum - save states: the metadata index in memory, the payloads on disk, and the gate that
// decides whether a state may be handed back to a core at all.
//
// The shape is one index plus separate payloads, and the reasoning below is the design the
// feature has always had rather than something invented for this file.
//
// ## THE COMPATIBILITY GATE IS THE WHOLE POINT OF THIS FILE
//
// A libretro save state is an opaque dump of a core's internal structs. `retro_unserialize` is
// NOT versioned and it is not required to validate what it is given. Handing a core a foreign
// state therefore does not reliably fail: it can SUCCEED into a machine whose internals are now
// subtly wrong, and that wrongness surfaces minutes later as a hang, a corrupted save file or a
// crash in code that has nothing to do with loading. That is the worst failure mode available,
// because the cause and the symptom are far enough apart that nobody connects them.
//
// So every record carries the core's id, the core's self-reported version and the exact byte
// length of the payload, and `refusal(for:)` refuses BEFORE the load rather than hoping the core
// notices. The four checks and what each one says are documented on `SaveStateRefusal`. An
// unknown on either side is treated as "cannot check this one" and falls through to the remaining
// checks, because a record written by an older build that did not store a version must not become
// unloadable: degrading to a weaker check is right, silently loading anyway is not, and refusing
// on missing metadata would throw away states that are almost certainly fine.
//
// ## Metadata in memory, payloads on disk
//
// Metadata is a few dozen bytes per state. Payloads are about 13 KB for the NES and a megabyte or
// more for the PlayStation. A list must never have to read a payload to draw itself, or opening a
// game's card would take time proportional to how much someone has played it. So the index is one
// small JSON file, read once when this object is built, and a payload is only ever read at the
// moment a state is actually being loaded.
//
// ## Fifty fixed slots, plus exactly one auto-save per game
//
// Manual saves live in slots 1 to 50 (`saveSlotCount()`, from the engine, so Android gets the same
// grid). Saving into a filled slot overwrites it, after the UI has asked. States written by the
// older accumulating scheme (slot numbers past 50) are moved into free slots by
// `migrateIntoSlots()` the first time this build reads the index, with the placement decided by the
// engine's `planSaveSlots`; if a game has more than 50, the extras stay as they are, listed under
// the grid, loadable and deletable. NOTHING IS DELETED BY THE MIGRATION.
//
// Earlier text, still true for the auto-save: manual saves took numbered slots and accumulated. The auto-save lives in its own namespace
// (`autoSlot`, a -1 sentinel no numbered slot can be) and is overwritten in place.
// Keeping the two apart means an auto-save can never consume a slot number the user was using,
// and the resume path never has to guess which of several records is the newest.
//
// ## Application Support, not Documents
//
// Documents is user-visible through the Files app because the app sets `UIFileSharingEnabled` so
// that cue and bin tracks can be dropped in. A slot system has to own its own namespace: if a
// payload can be renamed, moved or deleted underneath the index by anyone browsing the Continuum
// folder, then the index is a set of claims about files that may no longer be what it says they
// are. Artwork is kept out of Documents for the matching reason, and `ArtworkDisk.directory()`
// states it; this is the same decision applied to something less replaceable, because a lost
// cover is one download and a lost save state is lost progress.
//
// Application Support itself is the system directory handed to the cores, where a core looks for
// its BIOS and writes its savedata, so this is a SUBDIRECTORY of it rather than loose files.

import Foundation
// For the resign-active and background notifications that trigger the auto-save. Imported
// explicitly rather than relying on Foundation to bring UIKit along, which it does not.
import UIKit

// MARK: - One state

/// The metadata for a single save state. The payload is a separate file.
///
/// `coreId` and `coreVersion` are optional because the gate has to cope with a record written by a
/// build that did not know to store them. Everything the gate can check is stored; nothing it
/// checks is derived at load time from something that could have changed since.
struct SaveStateRecord: Identifiable, Codable, Hashable {

    /// The auto-save's slot. Outside the numbered sequence on purpose, so it can never collide
    /// with a slot the user is using.
    static let autoSlot = -1

    /// Which game this belongs to.
    ///
    /// THE GAME'S FILENAME, not its absolute path, and that difference is deliberate. An iOS app's
    /// container path contains a UUID that does not survive being uninstalled and reinstalled,
    /// while a game in Documents keeps the filename it arrived with (the cue-sheet rule in
    /// `LibraryEntry` guarantees it: renaming a track would break the game). `ArtworkStore` keys on
    /// the absolute path because a cover that loses its key is one download; a save state that
    /// loses its key is somebody's progress. The filename is also exactly what the engine is told
    /// as `contentId` at launch, so this matches what the core thinks it is running.
    let gameId: String

    /// `autoSlot` for the auto-save, otherwise the number shown to the user.
    let slot: Int

    /// Stored as well as being derivable from `slot`, because it is the flag every caller actually
    /// wants and a second reader should not have to know that -1 is magic.
    let isAuto: Bool

    let createdAt: Date

    /// The emulated frame the state was taken at. Metadata only: it is how a user tells two states
    /// of the same game apart when both were taken in the same minute.
    let frame: UInt64

    /// The payload length in bytes, as written. Checked against the real length of the file after
    /// it is read, which is what catches a write that did not finish.
    let byteCount: Int

    /// The core that wrote it, for example "pcsx_rearmed". Optional: see the type's note.
    let coreId: String?

    /// The core's own `library_version` string at the time of the save.
    let coreVersion: String?

    /// The user's name for this state. Empty means unnamed, and the slot number is shown alone.
    var label: String

    /// The core's option values the game was RUNNING WITH when this was saved, key to value.
    ///
    /// A state is a snapshot of the emulated machine, and several core options change what that
    /// machine is: Azahar's 3DS model, its audio emulation, its renderer. Loading a New 3DS state
    /// into an Old 3DS, or an LLE-audio state into HLE, crashes the core outright, and because
    /// every launch resumes the auto-save, changing such a setting and restarting crashed the app
    /// every time that game was opened. Nil for records written before this was stored.
    var coreOptions: [String: String]?

    /// Unique per game and slot, which is also the identity the UI needs: saving over the
    /// auto-save replaces a record rather than adding one.
    var id: String { isAuto ? "\(gameId)#auto" : "\(gameId)#\(slot)" }

    init(gameId: String, slot: Int, isAuto: Bool, createdAt: Date, frame: UInt64,
         byteCount: Int, coreId: String?, coreVersion: String?, label: String = "",
         coreOptions: [String: String]? = nil) {
        self.gameId = gameId
        self.slot = slot
        self.isAuto = isAuto
        self.createdAt = createdAt
        self.frame = frame
        self.byteCount = byteCount
        self.coreId = coreId
        self.coreVersion = coreVersion
        self.label = label
        self.coreOptions = coreOptions
    }

    /// The same state under another slot number. Used by the migration and nothing else.
    func renumbered(to newSlot: Int) -> SaveStateRecord {
        SaveStateRecord(gameId: gameId, slot: newSlot, isAuto: false, createdAt: createdAt,
                        frame: frame, byteCount: byteCount, coreId: coreId,
                        coreVersion: coreVersion, label: label, coreOptions: coreOptions)
    }

    // MARK: Storage

    private enum CodingKeys: String, CodingKey {
        case gameId, slot, isAuto, createdAt, frame, byteCount, coreId, coreVersion, label
        case coreOptions
    }

    /// Decodes field by field, each one falling back rather than throwing, exactly as
    /// `TouchLayout` does and for a much sharper version of the same reason.
    ///
    /// THE SYNTHESIZED INITIALISER THROWS THE MOMENT ANY ONE KEY IS MISSING, and this decoder runs
    /// over the whole index. So a single field renamed by a later build, or one record written by a
    /// build that did not have `coreVersion` yet, would fail the decode of the array and wipe every
    /// save state the user has. Per-field recovery keeps what it can still understand, and a record
    /// that keeps a weaker set of facts simply gets weaker compatibility checks, which is the
    /// documented behaviour of the gate rather than a special case.
    ///
    /// `createdAt` is carried as epoch seconds rather than as a `Date` so that it does not depend
    /// on the encoder's date strategy: a strategy changed in a later build would otherwise turn
    /// every timestamp into a decode failure.
    init(from decoder: Decoder) throws {
        let box = try decoder.container(keyedBy: CodingKeys.self)
        gameId = try box.decodeIfPresent(String.self, forKey: .gameId) ?? ""
        let storedSlot = try box.decodeIfPresent(Int.self, forKey: .slot) ?? Self.autoSlot
        slot = storedSlot
        // Falls back to the slot sentinel rather than to `false`. Reading a record with no flag as
        // a manual save would let it collide with a real numbered slot, and a record that claims
        // slot -1 is an auto-save by construction.
        isAuto = try box.decodeIfPresent(Bool.self, forKey: .isAuto) ?? (storedSlot < 0)
        let seconds = try box.decodeIfPresent(Double.self, forKey: .createdAt) ?? 0
        createdAt = Date(timeIntervalSince1970: seconds)
        frame = try box.decodeIfPresent(UInt64.self, forKey: .frame) ?? 0
        byteCount = try box.decodeIfPresent(Int.self, forKey: .byteCount) ?? 0
        // Absent stays absent rather than becoming an empty string: "" would read as a core id
        // that differs from every real one and would refuse a state that is probably fine.
        coreId = try box.decodeIfPresent(String.self, forKey: .coreId)
        coreVersion = try box.decodeIfPresent(String.self, forKey: .coreVersion)
        // Absent in every record written before slots could be named.
        label = try box.decodeIfPresent(String.self, forKey: .label) ?? ""
        // `try?` so a malformed map costs only the settings check, never the index.
        coreOptions = (try? box.decodeIfPresent([String: String].self, forKey: .coreOptions)) ?? nil
    }

    func encode(to encoder: Encoder) throws {
        var box = encoder.container(keyedBy: CodingKeys.self)
        try box.encode(gameId, forKey: .gameId)
        try box.encode(slot, forKey: .slot)
        try box.encode(isAuto, forKey: .isAuto)
        try box.encode(createdAt.timeIntervalSince1970, forKey: .createdAt)
        try box.encode(frame, forKey: .frame)
        try box.encode(byteCount, forKey: .byteCount)
        try box.encodeIfPresent(coreId, forKey: .coreId)
        try box.encodeIfPresent(coreVersion, forKey: .coreVersion)
        try box.encode(label, forKey: .label)
        try box.encodeIfPresent(coreOptions, forKey: .coreOptions)
    }

    // MARK: Display

    /// "Auto" or "Slot 3". The auto-save is never given a number, because the number would be -1.
    var slotLabel: String { isAuto ? "Auto" : "Slot \(slot)" }

    /// "Slot 3, before the boss", or just "Slot 3".
    var displayName: String { label.isEmpty ? slotLabel : "\(slotLabel), \(label)" }

    /// "bsnes 115", or whatever part of that was recorded.
    var coreLine: String {
        switch (coreId, coreVersion) {
        case let (id?, version?): return "\(id) \(version)"
        case let (id?, nil): return id
        case let (nil, version?): return "core version \(version)"
        default: return "core not recorded"
        }
    }

    /// The date and time it was taken, for a slot cell.
    var dateText: String {
        if createdAt.timeIntervalSince1970 <= 0 { return "date not recorded" }
        let formatter = DateFormatter()
        formatter.dateStyle = .medium
        formatter.timeStyle = .short
        return formatter.string(from: createdAt)
    }

    var sizeText: String {
        if byteCount <= 0 { return "unknown size" }
        let megabytes = Double(byteCount) / (1024.0 * 1024.0)
        if megabytes >= 1.0 { return String(format: "%.1f MB", megabytes) }
        return String(format: "%.0f KB", Double(byteCount) / 1024.0)
    }

    /// How long ago it was taken, in short fixed wording ("2m ago").
    ///
    /// Hand-rolled rather than `RelativeDateTimeFormatter` so that the wording is fixed and cannot
    /// change under a locale or an OS revision. These strings sit in a list next to a slot number
    /// and a frame count, and they need to stay short enough not to wrap.
    var ageText: String {
        let seconds = max(0, Date().timeIntervalSince(createdAt))
        if createdAt.timeIntervalSince1970 <= 0 { return "date not recorded" }
        if seconds < 60 { return "\(Int(seconds))s ago" }
        if seconds < 3600 { return "\(Int(seconds / 60))m ago" }
        if seconds < 86_400 { return "\(Int(seconds / 3600))h ago" }
        if seconds < 30 * 86_400 { return "\(Int(seconds / 86_400))d ago" }
        let formatter = DateFormatter()
        formatter.dateStyle = .medium
        formatter.timeStyle = .none
        return formatter.string(from: createdAt)
    }

    /// One line for a menu or a list row.
    var summaryLine: String {
        "\(displayName), \(ageText), \(sizeText), frame \(frame)"
    }
}

// MARK: - Why a load was refused

/// The four reasons a state may not be loaded, each with the sentence the user is shown.
///
/// ORDER MATTERS AND IS FIXED IN `SaveStates.refusal(for:)`: missing payload, then core id, then
/// core version, then the core settings it was saved under. Cheapest and most certain first.
/// There is no length reason any more; see the note at the end of `refusal(for:)`.
///
/// Every message names the actual values. "That state cannot be loaded" teaches the user nothing
/// and makes the app look broken; "saved by fceumm, mesen2 is running now" tells them what happened
/// and what to do about it.
enum SaveStateRefusal {
    /// The index has a record and the payload file is gone.
    case payloadMissing
    /// A different core is running now.
    case coreMismatch(saved: String, running: String)
    /// The same core, rebuilt since.
    case versionMismatch(core: String, saved: String, running: String)
    /// Saved under different core settings than the game is running with now.
    case settingsChanged(changed: [String])

    var message: String {
        switch self {
        case .payloadMissing:
            return "That state is no longer stored."
        case .coreMismatch(let saved, let running):
            return "A state can only be loaded by the core that wrote it: this one was saved by "
                + "\(saved), and \(running) is running now."
        case .versionMismatch(let core, let saved, let running):
            return "This state is from another version of \(core) (\(saved), this one is "
                + "\(running)). It isn't loaded, to keep your game safe."
        case .settingsChanged(let changed):
            let list = changed.isEmpty ? "the core settings" : changed.joined(separator: ", ")
            return "This state was saved with different emulator settings (\(list)), and loading "
                + "it now could crash the game. Set them back to load it."
        }
    }

    /// A short tag for the diagnostic line, where the sentence above would not fit.
    var tag: String {
        switch self {
        case .payloadMissing: return "payload missing"
        case .coreMismatch: return "different core"
        case .versionMismatch: return "core rebuilt"
        case .settingsChanged: return "core settings changed"
        }
    }
}

// MARK: - Where the bytes live

/// The on-disk half. Synchronous on purpose, which is the opposite of `ArtworkDisk`.
///
/// Artwork reads and decodes off the main actor because it happens while the user is scrolling a
/// shelf and a stall would be visible. Every write in here happens at one of three moments: a
/// deliberate tap, a session being torn down, or the app being told it is about to stop being
/// active. THE LAST ONE IS WHY THESE ARE NOT ASYNC. After `willResignActive` the app has a short
/// and unspecified amount of time before iOS suspends it, and work handed to a task that has not
/// run yet is work that may never run. A state written synchronously on the notification is a
/// state that exists; one dispatched asynchronously is a promise. The serialize itself already
/// takes the engine lock on this actor, so the alternative was never free either.
enum SaveStateDisk {

    /// The directory, created on demand. Nil only when there is no Application Support at all,
    /// which would mean a broken container rather than a condition to design for.
    static func directory() -> URL? {
        guard let support = FileManager.default.urls(for: .applicationSupportDirectory,
                                                     in: .userDomainMask).first else {
            return nil
        }
        var directory = support.appendingPathComponent("SaveStates", isDirectory: true)
        if !FileManager.default.fileExists(atPath: directory.path) {
            do {
                try FileManager.default.createDirectory(at: directory,
                                                        withIntermediateDirectories: true)
            } catch {
                return nil
            }
            // NOT excluded from backup, and that is the one difference from the artwork
            // directory that matters. Downloaded covers are reproducible, so they have no
            // business in a backup. A save state cannot be reproduced by anything: it is the
            // only file in this app that represents time the user spent.
            var resourceValues = URLResourceValues()
            resourceValues.isExcludedFromBackup = false
            try? directory.setResourceValues(resourceValues)
        }
        return directory
    }

    static func indexURL() -> URL? {
        directory()?.appendingPathComponent("index.json")
    }

    /// `<hash of the game's filename>-<slot>.state`, or `-auto.state`.
    ///
    /// The hash comes from `ArtworkDisk.key(forPath:)` rather than a second copy of FNV-1a in this
    /// file. It is a plain 64-bit string hash; the label says "path" because artwork hashes one,
    /// and what is handed to it here is the game's filename, for the reason recorded on
    /// `SaveStateRecord.gameId`. A game id and an artwork key can therefore be the same string,
    /// which is harmless: they are different directories and different suffixes.
    static func payloadURL(gameId: String, slot: Int, isAuto: Bool) -> URL? {
        let key = ArtworkDisk.key(forPath: gameId)
        let suffix = isAuto ? "auto" : String(slot)
        return directory()?.appendingPathComponent("\(key)-\(suffix).state")
    }

    static func exists(gameId: String, slot: Int, isAuto: Bool) -> Bool {
        guard let url = payloadURL(gameId: gameId, slot: slot, isAuto: isAuto) else { return false }
        return FileManager.default.fileExists(atPath: url.path)
    }

    /// Writes a payload. Returns nil on success, or the sentence to put on screen.
    ///
    /// `.atomic` so that a write interrupted by the app being killed leaves the previous payload
    /// intact rather than a truncated file that the byte-length check would later reject. That
    /// matters most for the auto-save, which is written precisely when the app is going away.
    static func write(_ data: Data, gameId: String, slot: Int, isAuto: Bool) -> String? {
        guard let url = payloadURL(gameId: gameId, slot: slot, isAuto: isAuto) else {
            return "no Application Support directory, so there is nowhere to keep it"
        }
        do {
            try data.write(to: url, options: .atomic)
            return nil
        } catch {
            return "it could not be written: \(error.localizedDescription)"
        }
    }

    /// Reads a payload, or nil when it is not there or cannot be read.
    ///
    /// NOT memory-mapped, unlike the artwork loader. A mapped file whose contents change or
    /// disappear underneath the mapping is undefined behaviour, and this buffer is handed
    /// straight to a core that copies it into its own structs.
    static func read(gameId: String, slot: Int, isAuto: Bool) -> Data? {
        guard let url = payloadURL(gameId: gameId, slot: slot, isAuto: isAuto) else { return nil }
        return try? Data(contentsOf: url)
    }

    @discardableResult
    static func remove(gameId: String, slot: Int, isAuto: Bool) -> Bool {
        guard let url = payloadURL(gameId: gameId, slot: slot, isAuto: isAuto) else { return false }
        return (try? FileManager.default.removeItem(at: url)) != nil
    }

    /// `<hash>-<slot>.png`: the picture shown in a slot. Optional in every sense: a state with no
    /// thumbnail is still a state, and the slot draws a plain card instead.
    static func thumbnailURL(gameId: String, slot: Int, isAuto: Bool) -> URL? {
        let key = ArtworkDisk.key(forPath: gameId)
        let suffix = isAuto ? "auto" : String(slot)
        return directory()?.appendingPathComponent("\(key)-\(suffix).png")
    }

    static func writeThumbnail(_ png: Data, gameId: String, slot: Int, isAuto: Bool) {
        guard let url = thumbnailURL(gameId: gameId, slot: slot, isAuto: isAuto) else { return }
        try? png.write(to: url, options: .atomic)
    }

    static func removeThumbnail(gameId: String, slot: Int, isAuto: Bool) {
        guard let url = thumbnailURL(gameId: gameId, slot: slot, isAuto: isAuto) else { return }
        try? FileManager.default.removeItem(at: url)
    }

    /// Moves a manual state's payload (and thumbnail, if any) to another slot number.
    ///
    /// Returns true when the payload is now at the new number, or when there was no payload to move
    /// (a record whose file is already gone is renumbered all the same, and still says it is gone).
    /// Refuses to overwrite: the migration only ever moves into a slot it has established is free,
    /// and a file already sitting there means something else is wrong, so nothing is touched.
    static func move(gameId: String, from oldSlot: Int, to newSlot: Int) -> Bool {
        guard let source = payloadURL(gameId: gameId, slot: oldSlot, isAuto: false),
              let target = payloadURL(gameId: gameId, slot: newSlot, isAuto: false) else {
            return false
        }
        let files = FileManager.default
        if files.fileExists(atPath: target.path) { return false }
        if files.fileExists(atPath: source.path) {
            do {
                try files.moveItem(at: source, to: target)
            } catch {
                return false
            }
        }
        if let oldThumb = thumbnailURL(gameId: gameId, slot: oldSlot, isAuto: false),
           let newThumb = thumbnailURL(gameId: gameId, slot: newSlot, isAuto: false),
           files.fileExists(atPath: oldThumb.path) {
            try? files.moveItem(at: oldThumb, to: newThumb)
        }
        return true
    }

    /// Where the frontend keeps a game's battery save (`SAVE_RAM`, the `.srm`).
    ///
    /// Its own directory, not the save directory handed to the cores: a core that writes its own
    /// save files there must never find one of ours under the same name.
    static func batteryURL(gameId: String) -> URL? {
        guard let support = FileManager.default.urls(for: .applicationSupportDirectory,
                                                     in: .userDomainMask).first else {
            return nil
        }
        let directory = support.appendingPathComponent("BatterySaves", isDirectory: true)
        if !FileManager.default.fileExists(atPath: directory.path) {
            try? FileManager.default.createDirectory(at: directory,
                                                     withIntermediateDirectories: true)
        }
        return directory.appendingPathComponent("\(gameId).srm")
    }

    /// A fresh, empty directory for a file about to be handed to the share sheet:
    /// tmp/ContinuumExports/<UUID>/, one per call.
    ///
    /// ONE FOLDER PER CALL, AND ONLY OLD ONES ARE SWEPT, WHICH IS THE FIX. This used to empty
    /// ContinuumExports on every call, so an export still open in the share sheet (or still being
    /// copied out by AirDrop or Save to Files) lost its file the moment anything else exported, and
    /// the save-format export reaches this twice for one tap. A folder each also means two exports
    /// under the same name (the same game's .srm, twice) can never overwrite each other. Anything
    /// older than `exportLifetime` is removed here, so exports still do not pile up in the
    /// container, and nothing a caller has just written is ever that old.
    static func exportDirectory() -> URL? {
        let manager = FileManager.default
        let root = manager.temporaryDirectory
            .appendingPathComponent("ContinuumExports", isDirectory: true)
        let cutoff = Date().addingTimeInterval(-exportLifetime)
        let dateKeys: Set<URLResourceKey> = [.creationDateKey, .contentModificationDateKey]
        if let items = try? manager.contentsOfDirectory(at: root,
                                                        includingPropertiesForKeys: Array(dateKeys),
                                                        options: []) {
            for item in items {
                // The NEWER of the two dates, so an item counts as old only when both say so. No
                // readable date means it cannot be shown to be old, so it stays; tmp is the
                // system's to purge anyway. Loose files from the old flat layout go the same way.
                let values = try? item.resourceValues(forKeys: dateKeys)
                let dates = [values?.creationDate, values?.contentModificationDate]
                    .compactMap { $0 }
                guard let newest = dates.max(), newest < cutoff else { continue }
                try? manager.removeItem(at: item)
            }
        }
        let directory = root.appendingPathComponent(UUID().uuidString, isDirectory: true)
        do {
            try manager.createDirectory(at: directory, withIntermediateDirectories: true)
        } catch {
            return nil
        }
        return directory
    }

    /// How long an export stays for the share sheet before a later export may sweep it. Long
    /// enough for a slow Save to Files or AirDrop, short enough that tmp does not fill up.
    private static let exportLifetime: TimeInterval = 10 * 60

    /// Writes the index. Returns nil on success, or a sentence.
    static func writeIndex(_ records: [SaveStateRecord]) -> String? {
        guard let url = indexURL() else {
            return "no Application Support directory, so the list could not be kept"
        }
        do {
            let encoder = JSONEncoder()
            // Sorted keys so two identical indexes produce identical bytes, which makes a
            // corrupted file obvious when it is read by eye on a device with no debugger.
            encoder.outputFormatting = [.sortedKeys]
            try encoder.encode(records).write(to: url, options: .atomic)
            return nil
        } catch {
            return "the list could not be written: \(error.localizedDescription)"
        }
    }

    /// Reads the index. An absent file is an empty list, not a failure: that is a first launch.
    ///
    /// Malformed JSON is the one thing per-field decoding cannot recover from, so it is caught
    /// here and reported as a count rather than thrown. The file is NOT deleted on a parse
    /// failure: leaving it alone means a future build with a fixed decoder can still read it,
    /// and the payloads it describes are still on disk either way.
    static func readIndex() -> (records: [SaveStateRecord], failure: String?) {
        guard let url = indexURL() else { return ([], "no Application Support directory") }
        guard let data = try? Data(contentsOf: url), !data.isEmpty else { return ([], nil) }
        do {
            let records = try JSONDecoder().decode([SaveStateRecord].self, from: data)
            return (records, nil)
        } catch {
            return ([], "the stored list could not be read: \(error.localizedDescription)")
        }
    }

    /// Every `.state` file in the directory, for the sweep that deletes them all.
    static func payloadFiles() -> [URL] {
        guard let directory = directory() else { return [] }
        guard let contents = try? FileManager.default.contentsOfDirectory(
            at: directory,
            includingPropertiesForKeys: [.fileSizeKey],
            options: [.skipsHiddenFiles]
        ) else { return [] }
        return contents.filter { $0.pathExtension == "state" }
    }
}

// MARK: - The store

/// Every save state on the device: the index, the four-check gate, and the auto-save.
///
/// An `ObservableObject` of its own rather than more properties on `EngineHost`, following
/// `ArtworkStore` and `EmulationSettings`: it has its own storage, its own defaults and its own
/// reason to exist, and `EngineHost` is already the largest type in the app.
@MainActor
final class SaveStates: ObservableObject {

    // MARK: State

    /// Every record, newest first within a game. Published so a list redraws when a state is
    /// written or deleted.
    @Published private(set) var records: [SaveStateRecord] = []

    /// This object's own read-out, for Settings and the diagnostics. Never an empty string, so a
    /// reader can always tell the difference between "nothing has happened" and "the line is not
    /// being written".
    @Published private(set) var line = "save states: nothing written yet"

    /// Whether launching a game restores its auto-save.
    ///
    /// Default ON. The argument for the default is that the auto-save exists precisely because a
    /// phone takes the app away mid-game: a resume that has to be asked for is a resume that has
    /// already been forgotten about by the time the user comes back. It is a toggle rather than a fixed behaviour because starting from the
    /// beginning is a legitimate thing to want, and the alternative would be deleting the
    /// auto-save to get it.
    @Published var resumesAutomatically: Bool = true {
        didSet {
            guard oldValue != resumesAutomatically else { return }
            UserDefaults.standard.set(resumesAutomatically, forKey: Self.resumeKey)
        }
    }

    /// Whether leaving a game or backgrounding the app writes that game's auto-save at all.
    ///
    /// A SEPARATE SWITCH FROM `resumesAutomatically`, because they are genuinely two different
    /// questions and collapsing them would take away a combination someone reasonably wants:
    /// keep writing the auto-save, so the game can be picked up from a game's card on purpose,
    /// but do not resume into it every time the game is launched. Writing and restoring are the
    /// two halves and each is worth its own control.
    ///
    /// Turning this off does NOT delete the auto-saves already written. They are still valid
    /// states and still loadable from a game's card, and deleting them would be this switch
    /// quietly destroying data rather than stopping a behaviour. "Delete every save state" is the
    /// control that deletes things, and it says so.
    ///
    /// Default ON. The auto-save exists precisely because a phone takes the app away mid-game,
    /// and the cost of it is one serialize at the moment a session ends rather than anything
    /// during play.
    @Published var autoSavesEnabled: Bool = true {
        didSet {
            guard oldValue != autoSavesEnabled else { return }
            UserDefaults.standard.set(autoSavesEnabled, forKey: Self.autoSaveKey)
        }
    }

    /// How many records named a payload that is not on disk, counted when the index was read.
    ///
    /// Reported rather than repaired. Dropping those records silently would be the app deciding on
    /// its own that a state the user took no longer exists, and the commonest cause is not
    /// corruption at all: it is a payload that has not been restored yet, or a directory that was
    /// not writable at the moment of a write. The row stays in the list and says so, and the gate
    /// refuses it with "That state is no longer stored." if it is tapped.
    @Published private(set) var missingPayloads = 0

    private let engine: ContinuumEngine

    /// Weak, and the same shape as `ArtworkStore.attach(host:)`. This object needs two things from
    /// the host that it cannot know by itself: which game is running, and the status line. Weak
    /// because the host owns this object.
    private weak var host: EngineHost?

    /// Notification tokens, removed in `deinit`. Block-based observers outlive the object that
    /// registered them unless they are removed by hand.
    private var observers: [NSObjectProtocol] = []

    /// The id and frame of the last auto-save written.
    ///
    /// The dedup for a real double-fire: leaving the player screen calls `stopSession()`, and
    /// closing the app calls `willResignActive` and `didEnterBackground`, and two of those three
    /// arrive together often enough to matter. Comparing against the emulated frame is better than
    /// a timestamp because it answers the question that actually matters, which is whether
    /// anything has happened since the last write. Nothing has advanced, so there is nothing to
    /// write, so the second trigger costs no serialize at all.
    private var lastAutoSaveKey: String?

    /// Guards against re-entering the write while one is in progress. `saveState()` takes the
    /// engine lock and does not call back into this object, so this is belt and braces rather
    /// than a known path.
    private var writingAuto = false

    private static let resumeKey = "continuum.saveStates.autoResume.v1"

    // MARK: Core settings a state depends on

    /// The option values the core was actually started with, taken once per launch by
    /// `noteSessionOptions()`. Changing a "restart required" option mid-game updates the stored
    /// value straight away, but the core keeps running with the old one until the restart, so
    /// a state taken in between belongs to the OLD value. This is what tells the two apart.
    private var sessionOptions: [String: String]?

    /// Options a 3DS state cannot survive a change of: the console model, the audio engine and
    /// the renderer all change what the core serializes. Loading a state across one of these was
    /// crashing the app after "Restart the game now".
    private static let stateSensitiveKeys: Set<String> = [
        "citra_is_new_3ds", "citra_audio_emulation", "citra_graphics_api",
        "citra_use_fastinterp", "citra_use_hw_shader", "citra_resolution_factor",
    ]

    /// Called by the host right after a core has loaded, before any resume.
    func noteSessionOptions() {
        guard let core = engine.currentCoreId(), !core.isEmpty else {
            sessionOptions = nil
            return
        }
        var snapshot: [String: String] = [:]
        for e in engine.coreOptionEntries(coreId: core) {
            snapshot[e.key] = e.current
        }
        sessionOptions = snapshot
    }

    /// The values a state written right now depends on.
    ///
    /// `inEffect`, from the engine: what the core was actually given. Build 126 used the stored
    /// choice whenever the engine did not flag a restart, and it stopped flagging one as soon as
    /// Azahar re-read its options, so an auto-save from a New 3DS was stamped "Old 3DS", passed
    /// the check after the restart, and crashed the core.
    func optionsInEffect() -> [String: String]? {
        guard let core = engine.currentCoreId(), !core.isEmpty else { return sessionOptions }
        var out: [String: String] = [:]
        for e in engine.coreOptionEntries(coreId: core) {
            out[e.key] = e.inEffect
        }
        return out.isEmpty ? nil : out
    }

    private static func isStateSensitive(_ e: CoreOptionEntry) -> Bool {
        if stateSensitiveKeys.contains(e.key) { return true }
        let text = (e.info + " " + e.label).lowercased()
        return text.contains("restart") || text.contains("(reload")
    }

    /// The labels of the state-sensitive options that differ between the state and the running
    /// session, or nil when it is safe. A record from before this check has no options stored;
    /// for those only the 3DS keys are compared, against their defaults.
    func settingsDifference(for record: SaveStateRecord) -> [String]? {
        guard let core = engine.currentCoreId(), !core.isEmpty,
              record.coreId == nil || record.coreId == core else { return nil }
        let entries = engine.coreOptionEntries(coreId: core)
        var changed: [String] = []
        for e in entries {
            // What the running game is really using, from the engine.
            let running = e.inEffect
            let saved: String
            if let stored = record.coreOptions {
                guard Self.isStateSensitive(e), let value = stored[e.key] else { continue }
                saved = value
            } else {
                guard Self.stateSensitiveKeys.contains(e.key) else { continue }
                saved = e.defaultValue
            }
            if saved != running {
                changed.append(e.label.isEmpty ? e.key : e.label)
            }
        }
        return changed.isEmpty ? nil : changed
    }
    private static let autoSaveKey = "continuum.saveStates.autoSave.v1"

    // MARK: Lifecycle

    init(engine: ContinuumEngine) {
        self.engine = engine

        // Read before anything can display, falling back to the default rather than to nil so a
        // first launch and a value corrupted by a crash behave identically. Note `didSet` does not
        // fire for an assignment made inside `init`, so this cannot loop back into the write above.
        if let stored = UserDefaults.standard.object(forKey: Self.resumeKey) as? Bool {
            resumesAutomatically = stored
        }
        // Read through `object(forKey:)` rather than `bool(forKey:)` for the same reason as above:
        // `bool(forKey:)` answers false for a key that was never written, which is
        // indistinguishable from a user who switched it off, and relying on that agreeing with the
        // default is how a default becomes impossible to change later.
        if let stored = UserDefaults.standard.object(forKey: Self.autoSaveKey) as? Bool {
            autoSavesEnabled = stored
        }

        hydrate()
        observe()
    }

    deinit {
        for observer in observers {
            NotificationCenter.default.removeObserver(observer)
        }
    }

    /// Wired after `EngineHost.init` has finished with `self`, exactly as `ArtworkStore.attach` is.
    func attach(host: EngineHost) {
        self.host = host
    }

    /// Re-reads the index after cloud sync replaced or merged it. See `CloudSync`.
    func reloadFromDisk() {
        hydrate()
    }

    /// Reads the index once. Payloads are deliberately not touched beyond asking whether each one
    /// exists, which is a stat and not a read.
    private func hydrate() {
        let (stored, failure) = SaveStateDisk.readIndex()
        // A record with no game id cannot be matched to a game, shown under one or deleted with
        // one, so it is the one thing dropped here. Counted, not ignored.
        let usable = stored.filter { !$0.gameId.isEmpty }
        let dropped = stored.count - usable.count
        records = Self.sortedNewestFirst(usable)
        let migration = migrateIntoSlots()
        refreshMissingCount()

        var parts: [String] = []
        if let failure {
            parts.append("save states: \(failure)")
        } else {
            parts.append("save states: \(records.count) record(s) for \(gameCount) game(s)")
        }
        if dropped > 0 {
            parts.append("\(dropped) unreadable record(s) skipped")
        }
        if missingPayloads > 0 {
            parts.append("\(missingPayloads) payload(s) not on disk")
        }
        if let migration {
            parts.append(migration)
        }
        line = parts.joined(separator: ", ")
    }

    /// Moves states from the old accumulating numbering into the 50-slot grid. See the file header.
    ///
    /// Idempotent: once every manual state is in 1...50 there is nothing for it to do, so it costs
    /// one pass over the index on every launch after the first. Returns a phrase for the read-out
    /// when it did something, nil when it did not.
    private func migrateIntoSlots() -> String? {
        let limit = Self.slotCount
        var updated = records
        var moved = 0
        var stuck = 0
        var overflow = 0
        for gameId in Set(records.map { $0.gameId }) {
            let manual = records.filter { $0.gameId == gameId && !$0.isAuto }
            guard manual.contains(where: { $0.slot < 1 || $0.slot > limit }) else { continue }
            let plan = planSaveSlots(existing: manual.map {
                ExistingSlot(slot: Int64($0.slot), createdAt: $0.createdAt.timeIntervalSince1970)
            })
            for (record, placement) in zip(manual, plan) {
                switch placement {
                case .keep:
                    continue
                case .move(_, let to):
                    let target = Int(to)
                    if SaveStateDisk.move(gameId: gameId, from: record.slot, to: target) {
                        updated = updated.map { $0.id == record.id ? record.renumbered(to: target) : $0 }
                        moved += 1
                    } else {
                        // Left exactly where it was, under its old number, still loadable.
                        stuck += 1
                    }
                case .overflow:
                    overflow += 1
                }
            }
        }
        guard moved > 0 || stuck > 0 || overflow > 0 else { return nil }
        if moved > 0 {
            records = Self.sortedNewestFirst(updated)
            if let failure = SaveStateDisk.writeIndex(records) {
                return "moved \(moved) state(s) into slots, but \(failure)"
            }
        }
        var parts = ["moved \(moved) state(s) into the 50 slots"]
        if overflow > 0 { parts.append("\(overflow) kept as extras past slot 50") }
        if stuck > 0 { parts.append("\(stuck) could not be moved and kept their old number") }
        return parts.joined(separator: ", ")
    }

    /// The two triggers, plus the reason each one is here.
    private func observe() {
        let centre = NotificationCenter.default

        // `queue: .main` makes the delivery queue this app's guarantee rather than a framework's
        // promise, and `Task { @MainActor in }` is the ISOLATION, which is a different thing from
        // the thread. Whether the block NotificationCenter takes is `@Sendable` varies by SDK, and
        // calling a main-actor method straight from the nonisolated case is a compile error rather
        // than a warning. `PhysicalControllers.observe()` carries the full account.
        //
        // The hop costs one main-actor turn. That is acceptable here and it is worth being honest
        // about why: iOS gives an app a short window after these notifications, and a turn is
        // nothing next to it, but a task that had to wait behind a long main-actor job could still
        // lose the race. The `stopSession()` trigger is the one that is guaranteed to have run,
        // because it is called inline on the way out of a game.
        observers = [
            // The load-bearing one. Fires for a home swipe, an app switch, a call, or the control
            // centre, and it fires BEFORE the app is suspended, which `didEnterBackground` does
            // not always do in time.
            centre.addObserver(forName: UIApplication.willResignActiveNotification,
                               object: nil, queue: .main) { [weak self] _ in
                Task { @MainActor in
                    // The battery save first and unconditionally: it is the game's own save, and
                    // unlike the auto-save it has no switch, because losing an in-game save is
                    // never something a user chose.
                    self?.persistBatterySave(reason: "the app was leaving the front")
                    self?.writeAutoSave(reason: "the app was leaving the front")
                }
            },
            // The backstop. A transient interruption that never became a background transition has
            // already been covered above, and the frame comparison makes this second trigger free
            // when nothing has been emulated in between.
            // Low memory while playing (the 3DS and PSP cores are big) is what comes just before
            // iOS kills a foreground app, and nothing saved then. The battery save is small and
            // safe to write here; the auto-save is not attempted (it allocates the whole state).
            centre.addObserver(forName: UIApplication.didReceiveMemoryWarningNotification,
                               object: nil, queue: .main) { [weak self] _ in
                Task { @MainActor in self?.persistBatterySave(reason: "the phone was low on memory") }
            },
            centre.addObserver(forName: UIApplication.willTerminateNotification,
                               object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated {
                    self?.persistBatterySave(reason: "the app was closing")
                    self?.writeAutoSave(reason: "the app was closing")
                }
            },
            centre.addObserver(forName: UIApplication.didEnterBackgroundNotification,
                               object: nil, queue: .main) { [weak self] _ in
                Task { @MainActor in self?.writeAutoSave(reason: "the app went to the background") }
            },
        ]

        // A BATTERY-SAVE TIMER, unlike the auto-save. Battery saves were written only when the app
        // left the front or the game was left, so a crash (PSP, this week) lost every in-game save
        // made since launch. SAVE_RAM is small, and the engine writes nothing when it is unchanged.
        batteryTimer?.invalidate()
        batteryTimer = Timer.scheduledTimer(withTimeInterval: 20, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.persistBatterySave(reason: "periodic") }
        }

        // DELIBERATELY NO TIMER (for the auto-save state). `retro_serialize` on a PlayStation state is a megabyte of struct
        // copying inside the engine lock, and a hitch every few seconds while a game is being
        // played is a worse experience than an auto-save that is a few minutes older than it could
        // have been. The rewind tape already covers the "undo the last few seconds" case, and it
        // is built for that: it snapshots on the engine's own thread against a memory budget.
        //
        // These are the APP-level notifications rather than the scene ones, and the app has exactly
        // one `WindowGroup`, so the two are the same event here. If a future iOS ever stops posting
        // the app-level pair to a scene-based app, the replacement is a `.onChange(of: scenePhase)`
        // in `ContinuumApp.body` calling this method, NOT a timer: the trigger would move and the
        // reasoning above would not. Worth naming, because an auto-save that silently stopped
        // firing looks exactly like a save system that never worked, and `stopSession()` would go on
        // covering the "left the game" half and hide it.
    }

    // MARK: Reading the index

    private static func sortedNewestFirst(_ list: [SaveStateRecord]) -> [SaveStateRecord] {
        list.sorted { $0.createdAt > $1.createdAt }
    }

    /// How many distinct games have at least one state.
    var gameCount: Int { Set(records.map { $0.gameId }).count }

    /// Every state for one game, newest first.
    func states(forGameId gameId: String) -> [SaveStateRecord] {
        records.filter { $0.gameId == gameId }
    }

    func states(for entry: LibraryEntry) -> [SaveStateRecord] {
        states(forGameId: Self.gameId(for: entry))
    }

    func autoState(forGameId gameId: String) -> SaveStateRecord? {
        records.first { $0.gameId == gameId && $0.isAuto }
    }

    func hasAutoState(for entry: LibraryEntry) -> Bool {
        autoState(forGameId: Self.gameId(for: entry)) != nil
    }

    /// The id a library entry maps to. One place, so a saver and a lister cannot disagree.
    static func gameId(for entry: LibraryEntry) -> String { entry.name }

    /// Whether a payload is actually on disk, for a row that wants to say so before it is tapped.
    func isStored(_ record: SaveStateRecord) -> Bool {
        SaveStateDisk.exists(gameId: record.gameId, slot: record.slot, isAuto: record.isAuto)
    }

    // MARK: The grid

    /// Manual slots per game. From the engine, so every platform has the same grid.
    static var slotCount: Int { Int(saveSlotCount()) }

    /// The state in one slot, or nil when it is empty.
    func manualState(forGameId gameId: String, slot: Int) -> SaveStateRecord? {
        records.first { $0.gameId == gameId && !$0.isAuto && $0.slot == slot }
    }

    /// States outside 1...50: only ever the extras of a game that had more than 50 before the
    /// grid existed. Listed under the grid so they are never invisible.
    func overflowStates(forGameId gameId: String) -> [SaveStateRecord] {
        records.filter {
            $0.gameId == gameId && !$0.isAuto && ($0.slot < 1 || $0.slot > Self.slotCount)
        }
    }

    /// The lowest empty slot, or nil when all 50 are taken.
    ///
    /// The LOWEST, now that the numbers are a fixed grid rather than a running count: "save to a
    /// new slot" fills the grid from the top, and a slot freed by a delete is a hole the user can
    /// see and expects to be reused.
    func firstFreeSlot(forGameId gameId: String) -> Int? {
        let used = Set(states(forGameId: gameId).filter { !$0.isAuto }.map { $0.slot })
        return (1...Self.slotCount).first { !used.contains($0) }
    }

    /// Bumped whenever a thumbnail lands, so a slot grid that is on screen redraws its pictures.
    @Published private(set) var thumbnailGeneration = 0

    /// Clears the load guard once the game has run on after a load. See `load`.
    private var loadGuardTask: Task<Void, Never>?

    /// The thumbnail for a state, if one was captured.
    func thumbnail(for record: SaveStateRecord) -> UIImage? {
        guard let url = SaveStateDisk.thumbnailURL(gameId: record.gameId, slot: record.slot,
                                                   isAuto: record.isAuto),
              let data = try? Data(contentsOf: url) else { return nil }
        return UIImage(data: data)
    }

    // MARK: The gate

    /// Whether this state may be handed to the running core, and if not, why not.
    ///
    /// THE ORDER IS THE CONTRACT, and it runs from the cheapest and most certain to the strongest:
    ///
    ///   1. is the payload still on disk
    ///   2. is the running core the one that wrote it
    ///   3. is it the same BUILD of that core (a different build is allowed when the engine records
    ///      that pair as proven compatible: `saveStateVersionLoads`, core_updates.rs)
    ///   4. was it saved under the same restart-required core settings
    ///
    /// Each check needs both halves to be known. A record with no stored core id, or a running core
    /// that reports no id, means that particular question cannot be answered, so it falls through
    /// to the next check rather than failing: the alternative would make every state written by an
    /// older build permanently unloadable. The length is not compared (see the end of this function).
    ///
    /// Returns nil when the state may be loaded.
    func refusal(for record: SaveStateRecord) -> SaveStateRefusal? {
        guard SaveStateDisk.exists(gameId: record.gameId, slot: record.slot,
                                   isAuto: record.isAuto) else {
            return .payloadMissing
        }

        let runningCore = engine.currentCoreId()
        if let saved = record.coreId, !saved.isEmpty,
           let running = runningCore, !running.isEmpty, saved != running {
            return .coreMismatch(saved: saved, running: running)
        }

        let runningVersion = engine.coreVersion()
        if let saved = record.coreVersion, !saved.isEmpty,
           let running = runningVersion, !running.isEmpty,
           !saveStateVersionLoads(coreId: record.coreId ?? runningCore ?? "",
                                  savedVersion: saved, runningVersion: running) {
            return .versionMismatch(core: record.coreId ?? runningCore ?? "the core",
                                    saved: saved, running: running)
        }

        if let changed = settingsDifference(for: record) {
            return .settingsChanged(changed: changed)
        }

        // NO LENGTH CHECK, and there used to be one: a state shorter than the size the core reports
        // right now was refused as "too short". That broke every 3DS state on build 125 (14.6 MB
        // saved, the core asking for 19.2 MB, then 17.5 MB): Azahar's figure is the size of a state
        // written THIS instant, and it moves as the game runs. PPSSPP rounds its figure up and
        // Flycast measures, so the PSP and Dreamcast could hit it too. The engine now pads a short
        // state instead (`plan_unserialize` in Rust), so a core can never read past the end of one,
        // and a file cut short is still caught by the length check in `load`, against the list.
        // Asking the size also cost the 3DS a full serialisation, and paused PPSSPP's emulation
        // thread without resuming it.
        return nil
    }

    // MARK: Saving

    /// Saves the running game into its next free numbered slot.
    ///
    /// Reports on `line` and on the host's status line, because both matter: the status line is
    /// what a player is looking at, and `line` is what the Settings screen and the diagnostics
    /// panel show later.
    func saveToNewSlot() {
        guard let entry = runningEntry() else {
            report("save state ignored: no game is running")
            return
        }
        let gameId = Self.gameId(for: entry)
        guard let slot = firstFreeSlot(forGameId: gameId) else {
            report("all \(Self.slotCount) slots for \(gameId) are full, so nothing was saved; open "
                   + "Save slots and overwrite or delete one")
            return
        }
        saveToSlot(slot)
    }

    /// Saves the running game into one slot, replacing whatever was there.
    ///
    /// THE CALLER HAS ALREADY ASKED. The slot grid confirms before overwriting a filled slot; this
    /// method is the write, and a name the user gave the old state is kept for the new one, since
    /// they asked to save "into" that slot rather than to start a different one.
    func saveToSlot(_ slot: Int) {
        guard let entry = runningEntry() else {
            report("save state ignored: no game is running")
            return
        }
        guard (1...Self.slotCount).contains(slot) else {
            report("slot \(slot) is outside the \(Self.slotCount) slots, so nothing was saved")
            return
        }
        let gameId = Self.gameId(for: entry)
        let previous = manualState(forGameId: gameId, slot: slot)
        write(gameId: gameId, slot: slot, isAuto: false, label: previous?.label ?? "",
              describe: { record in
                  "\(previous == nil ? "saved" : "overwrote") \(record.slotLabel.lowercased()) for "
                      + "\(gameId), \(record.sizeText) at frame \(record.frame)"
              })
    }

    /// Names a state. An empty name clears it.
    func rename(_ record: SaveStateRecord, to name: String) {
        let trimmed = String(name.trimmingCharacters(in: .whitespacesAndNewlines).prefix(60))
        guard let index = records.firstIndex(where: { $0.id == record.id }) else {
            report("that state is no longer in the list, so it was not renamed")
            return
        }
        records[index].label = trimmed
        if let failure = SaveStateDisk.writeIndex(records) {
            report("renamed \(record.slotLabel.lowercased()), but \(failure)")
        } else {
            report(trimmed.isEmpty
                   ? "cleared the name of \(record.slotLabel.lowercased())"
                   : "named \(record.slotLabel.lowercased()) \"\(trimmed)\"")
        }
    }

    /// Writes this game's auto-save, overwriting the previous one.
    ///
    /// IT DOES NOT TOUCH THE STATUS LINE, and that is the one deliberate difference from a manual
    /// save. This fires while the player is being left or the app is being put away, so the status
    /// line is about to say something the user asked for, and an auto-save announcing itself over
    /// the top of that would be the app talking about its own housekeeping. The auto-save is still
    /// recorded on `line`, which is what Settings and the diagnostics panel read, because a lost
    /// auto-save that left no trace anywhere is how somebody loses an hour and never finds out why.
    func writeAutoSave(reason: String) {
        // Checked first, and silently. This fires from a notification and from `stopSession`, so a
        // report here would put a line on the status strip every time the app was backgrounded to
        // say that something the user switched off had not happened.
        guard autoSavesEnabled else { return }
        guard !writingAuto else { return }
        // After joining someone else's online game the running state is THEIRS, and writing it
        // over this phone's auto slot would replace this player's own progress. See `Netplay.swift`.
        guard host?.suppressAutoSave != true else { return }
        guard let entry = runningEntry() else { return }
        let gameId = Self.gameId(for: entry)
        guard autoSaveHeldFor != gameId else { return }

        // Nothing has been emulated since the last auto-save, so the payload would be identical.
        // See `lastAutoSaveKey`.
        let frame = engine.frameCount()
        let key = "\(gameId)#\(frame)"
        guard key != lastAutoSaveKey else { return }

        writingAuto = true
        defer { writingAuto = false }

        let written = write(gameId: gameId, slot: SaveStateRecord.autoSlot, isAuto: true,
                           describe: { record in
                               "auto-saved \(gameId) at frame \(record.frame), "
                                   + "\(record.sizeText) (\(reason))"
                           }, announce: false)
        // Recorded from the record that was actually written rather than from the frame read at the
        // top of this function. They are the same number today, because the engine is ticked from
        // the display link on this actor and nothing can advance a frame in the middle of this
        // function, but taking it from the record means the dedup stays correct if that ever stops
        // being true.
        if let written {
            lastAutoSaveKey = "\(gameId)#\(written.frame)"
        }
    }

    /// The one write path: serialize, check, store the payload, then update the index.
    ///
    /// ORDER IS LOAD-BEARING. The payload is written BEFORE the index is, so an interrupted write
    /// leaves an orphaned payload, which costs some bytes and nothing else. The other order would
    /// leave the index claiming a state that was never stored, which is a row that fails when it is
    /// tapped, and the whole point of keeping metadata separate is that the list can be trusted.
    @discardableResult
    private func write(gameId: String, slot: Int, isAuto: Bool, label: String = "",
                       describe: (SaveStateRecord) -> String,
                       announce: Bool = true) -> SaveStateRecord? {
        // No separate "does this core support states" question first. The engine already refuses
        // a core that does not, with a sentence, and asking cost the 3DS a whole extra
        // serialisation per save: Azahar answers the size question by writing the full state.
        let bytes: Data
        do {
            // No `Data(...)` around this. UniFFI already hands back `Data` for a Rust `Vec<u8>`,
            // and re-wrapping it compiled while copying up to a megabyte for nothing.
            bytes = try engine.saveState()
        } catch {
            report("save state refused by \(engine.currentCoreId() ?? "the core"): \(error)",
                   announce: announce)
            return nil
        }
        guard !bytes.isEmpty else {
            report("save state came back empty for \(gameId); nothing was written",
                   announce: announce)
            return nil
        }

        if let failure = SaveStateDisk.write(bytes, gameId: gameId, slot: slot, isAuto: isAuto) {
            report("save state for \(gameId) was not kept: \(failure)", announce: announce)
            return nil
        }

        let record = SaveStateRecord(
            gameId: gameId,
            slot: slot,
            isAuto: isAuto,
            createdAt: Date(),
            frame: engine.frameCount(),
            byteCount: bytes.count,
            // Stored at the moment of the save and never derived later. These three values are the
            // whole gate, and reading them back from a live engine at load time would be comparing
            // the core against itself.
            coreId: engine.currentCoreId(),
            coreVersion: engine.coreVersion(),
            label: label,
            coreOptions: optionsInEffect()
        )

        // Replaces any record with the same identity, which is how the auto-save is overwritten in
        // place and why a numbered slot cannot be shadowed by a second record.
        var updated = records.filter { $0.id != record.id }
        updated.append(record)
        records = Self.sortedNewestFirst(updated)

        if let failure = SaveStateDisk.writeIndex(records) {
            // The payload is on disk and this session can see it, but a relaunch will not. Said
            // plainly rather than reported as a success. The record is NOT returned, so the
            // auto-save path treats this as the failure it is and keeps the explanation on screen.
            report("saved the state for \(gameId), but \(failure), so it will not survive a "
                   + "relaunch", announce: announce)
            return nil
        }

        refreshMissingCount()
        report(describe(record), announce: announce)
        // AFTER the payload and the index are safely written, and never for the auto-save: the
        // auto-save runs while the app is leaving the front, and a GPU readback is the last thing to
        // add to that window. A manual save is a tap with the game on screen.
        if !isAuto {
            captureThumbnail(gameId: gameId, slot: slot)
        }
        return record
    }

    /// Captures the game's picture as a slot's picture.
    ///
    /// The readback itself is synchronous and brief (it is the same call the cover capture uses);
    /// the PNG encode runs off the main actor. A failure costs only the picture, so it is not
    /// reported over the save's own line.
    ///
    /// A HEIGHT ONLY, and the width is the engine's: the game's own proportions, so a DS slot is
    /// tall and a NES slot is wide instead of every game squeezed into one 4:3 box. 288 rows so the
    /// picture is still sharp on a Retina screen, where the old 144 was soft.
    private func captureThumbnail(gameId: String, slot: Int) {
        SaveStateDisk.removeThumbnail(gameId: gameId, slot: slot, isAuto: false)
        guard let frame = try? engine.captureFrame(width: 0, height: 288) else { return }
        Task { [weak self] in
            let (png, _) = await CapturedCover.pngData(width: frame.width, height: frame.height,
                                                       rgba: frame.rgba)
            guard let png else { return }
            SaveStateDisk.writeThumbnail(png, gameId: gameId, slot: slot, isAuto: false)
            self?.thumbnailGeneration += 1
        }
    }

    /// Recounts the records whose payload is not on disk. Called after every mutation, because the
    /// count is shown in Settings and a stale one would be a claim about the filesystem that is no
    /// longer true. A `stat` per record over a list of dozens, so it costs nothing worth saving.
    private func refreshMissingCount() {
        missingPayloads = records.filter {
            !SaveStateDisk.exists(gameId: $0.gameId, slot: $0.slot, isAuto: $0.isAuto)
        }.count
    }

    // MARK: Loading

    /// Loads a state into the running session, or explains why it will not.
    ///
    /// Returns whether the load happened, because the resume path needs to know and the UI does
    /// not. Synchronous, all the way through: the payload read is one file, and doing it here
    /// rather than in a task removes a whole class of bug that would otherwise need a launch token:
    /// an awaited read that completes after the user has already started a different game and
    /// pushes one game's state into another's core.
    @discardableResult
    func load(_ record: SaveStateRecord) -> Bool {
        guard let entry = runningEntry() else {
            report("states can only be loaded into a running game, so nothing was loaded")
            return false
        }
        // The running game has to be the game the state belongs to. The core id check below would
        // usually catch this, and usually is not good enough: two Mega Drive games run on the same
        // core, produce the same state size and would sail through every check in the gate.
        guard Self.gameId(for: entry) == record.gameId else {
            report("that state belongs to \(record.gameId) and \(entry.name) is running, so it "
                   + "was not loaded")
            return false
        }

        if let refusal = refusal(for: record) {
            report("state not loaded (\(refusal.tag)): \(refusal.message)")
            return false
        }

        guard let data = SaveStateDisk.read(gameId: record.gameId, slot: record.slot,
                                            isAuto: record.isAuto) else {
            report("state not loaded: \(SaveStateRefusal.payloadMissing.message)")
            return false
        }
        // The length the file actually has against the length the list recorded, which catches a
        // payload truncated by a write that did not finish. Its own sentence, because the figure
        // being disagreed with here is the list's, not a core's.
        if record.byteCount > 0, data.count != record.byteCount {
            report("state not loaded: its file is \(data.count) bytes and the list recorded "
                   + "\(record.byteCount), so the file was not written completely.")
            return false
        }

        // THE LOAD GUARD (feedback.rs). A save that was being loaded when the app closed last time
        // is not loaded again by itself: once is a crash, every start of the game would be a crash
        // loop. The auto-save is skipped once; a slot needs a second tap.
        let guardKey = record.isAuto ? "auto:\(record.gameId)"
            : "slot:\(record.gameId)#\(record.slot)"
        if feedbackLoadBlocked(key: guardKey) {
            if record.isAuto {
                // The message promises the auto-save is still there; keep that true.
                autoSaveHeldFor = record.gameId
                report("Started \(record.gameId) fresh: its auto-save crashed the app last time, "
                       + "so I skipped it once. It's still there.")
            } else {
                report("Didn't load \(record.slotLabel.lowercased()): it crashed the app last "
                       + "time. Tap Load again if you want to try anyway.")
            }
            return false
        }
        feedbackLoadBegin(key: guardKey)

        do {
            // Passed straight through. UniFFI maps the Rust `Vec<u8>` to `Data` here, not to
            // `[UInt8]`, so wrapping it in `Array(...)` was both a compile error and a pointless
            // copy of up to a megabyte.
            try engine.loadState(data: data)
        } catch {
            feedbackLoadEnd()
            // The gate passed and the core still refused. Reported rather than swallowed: this is
            // the one path that says the four checks were not enough, and it is worth knowing.
            report("\(engine.currentCoreId() ?? "the core") rejected that state: \(error)")
            return false
        }
        // Ten seconds of the game running on after the load clears the guard.
        loadGuardTask?.cancel()
        loadGuardTask = Task {
            try? await Task.sleep(nanoseconds: 10_000_000_000)
            if !Task.isCancelled {
                feedbackLoadEnd()
            }
        }

        // The engine clears the rewind tape on a load of its own accord, because winding back past
        // a load would take the player somewhere they never were. Nothing to do here, and this note
        // is here so the next reader does not go looking for the missing call.
        report("loaded \(record.slotLabel.lowercased()) for \(record.gameId), taken "
               + "\(record.ageText) at frame \(record.frame)")
        // A numbered slot with no picture (imported from a file that carried none, or saved before
        // pictures worked) gets one now, from the game as it stands just after the load.
        if !record.isAuto, thumbnail(for: record) == nil {
            pictureAfterLoad(record)
        }
        return true
    }

    /// Takes a loaded slot's missing picture once the game has drawn the loaded moment.
    ///
    /// Not at once: the core's last frame is still the one from before the load until it has run
    /// again. So this waits for the frame counter to move on by a handful of frames (a paused game
    /// simply waits, up to about a minute), and gives up if the game, or what is in that slot,
    /// changes in the meantime.
    private func pictureAfterLoad(_ record: SaveStateRecord) {
        let gameId = record.gameId
        let slot = record.slot
        let created = record.createdAt
        let startFrame = engine.frameCount()
        Task { [weak self] in
            for _ in 0..<240 {
                try? await Task.sleep(nanoseconds: 250_000_000)
                guard let self else { return }
                guard let entry = self.runningEntry(), SaveStates.gameId(for: entry) == gameId,
                      let current = self.manualState(forGameId: gameId, slot: slot),
                      current.createdAt == created else { return }
                if self.thumbnail(for: current) != nil { return }
                let now = self.engine.frameCount()
                // Either way round: a core may count from the loaded state's frame.
                if now > startFrame + 10 || now + 10 < startFrame {
                    self.captureThumbnail(gameId: gameId, slot: slot)
                    return
                }
            }
        }
    }

    /// The resume path, called by `EngineHost.launch` on a successful launch.
    ///
    /// Returns whether the game was resumed. Every outcome that is not "there was nothing to
    /// resume" writes a line, because a game that silently starts from the beginning when the user
    /// expected their auto-save is indistinguishable from lost progress.
    /// `evenIfResumeIsOff`: the restart after a core setting ("Restart the game now"), which
    /// resumes from the auto-save it has just written whatever "Pick up where you left off" says,
    /// or the restart would throw the player's progress away.
    @discardableResult
    func resumeIfPossible(entry: LibraryEntry, evenIfResumeIsOff: Bool = false) -> Bool {
        // Auto-save off: "Pick up where you left off" is greyed out in Settings, and nothing new is
        // being written, so resuming would load an old auto-save left from before it was switched
        // off, sending the player back to an old spot every time.
        guard autoSavesEnabled, resumesAutomatically || evenIfResumeIsOff else { return false }
        guard let record = autoState(forGameId: Self.gameId(for: entry)) else { return false }

        if let refusal = refusal(for: record) {
            if case .payloadMissing = refusal {
                report("could not resume \(entry.name) (\(refusal.tag)): \(refusal.message) "
                       + "Starting from the beginning.")
                return false
            }
            // Refused, but the auto-save is real progress (another core, a rebuilt core or other
            // settings wrote it). Leaving or backgrounding this session writes the auto-save in
            // place, so it is moved out of the way FIRST (review finding IOS-02).
            report(keepRefusedAutoSave(record, refusal: refusal, entry: entry))
            return false
        }

        guard load(record) else { return false }
        // Overwrites the line `load` just wrote, on purpose: "resumed" is the thing that happened
        // from the user's point of view, and a launch that resumed should not read like a manual
        // load they did not ask for.
        report("resumed \(entry.name) from the auto-save, taken \(record.ageText) at frame "
               + "\(record.frame)")
        // The auto-save was just consumed, and the emulated frame is now the frame it was taken at,
        // so the next trigger would find nothing to do. Recorded so that is the case for real
        // rather than by luck.
        lastAutoSaveKey = "\(record.gameId)#\(engine.frameCount())"
        return true
    }

    /// The refused-auto-save rule on EVERY launch, not only one that resumes. With resume switched
    /// off in Settings, or a launch that loads a chosen state instead (`resumingAuto: false`),
    /// `resumeIfPossible` never looked at the auto-save, and the next exit wrote this session over
    /// an auto-save another core (or a core this version no longer has, after the licence swap)
    /// made. Called right after `noteSessionOptions`, so the settings comparison is this
    /// session's. A refused auto-save is moved into a free numbered slot, never overwritten.
    func protectAutoSaveFromAnotherCore(entry: LibraryEntry) {
        guard let record = autoState(forGameId: Self.gameId(for: entry)),
              let refusal = refusal(for: record) else { return }
        switch refusal {
        case .coreMismatch, .versionMismatch, .settingsChanged:
            report(keepRefusedAutoSave(record, refusal: refusal, entry: entry))
        case .payloadMissing:
            return
        }
    }

    /// Moves an auto-save this session may not load into the game's lowest free numbered slot,
    /// keeping the core, version and settings it was made with (so it still loads on that core),
    /// and returns the line for the player. With no free slot, or if the move fails, nothing moves
    /// and this session does not auto-save over it (`autoSaveHeldFor`). Never deletes anything.
    func keepRefusedAutoSave(_ record: SaveStateRecord, refusal: SaveStateRefusal,
                             entry: LibraryEntry) -> String {
        let gameId = record.gameId
        let coreName = Self.shortCoreName(record.coreId)
        guard let slot = firstFreeSlot(forGameId: gameId) else {
            autoSaveHeldFor = gameId
            return "\(entry.name) started fresh. Your old auto-save is kept, but all slots are "
                + "full, so this time it won't auto-save."
        }
        let files = FileManager.default
        guard let source = SaveStateDisk.payloadURL(gameId: gameId, slot: record.slot, isAuto: true),
              let target = SaveStateDisk.payloadURL(gameId: gameId, slot: slot, isAuto: false),
              !files.fileExists(atPath: target.path),
              (try? files.moveItem(at: source, to: target)) != nil else {
            autoSaveHeldFor = gameId
            return "\(entry.name) started fresh. Your old auto-save is kept, and this time it "
                + "won't auto-save over it."
        }
        if let oldThumb = SaveStateDisk.thumbnailURL(gameId: gameId, slot: record.slot, isAuto: true),
           let newThumb = SaveStateDisk.thumbnailURL(gameId: gameId, slot: slot, isAuto: false),
           files.fileExists(atPath: oldThumb.path) {
            try? files.moveItem(at: oldThumb, to: newThumb)
        }
        let kept = SaveStateRecord(gameId: gameId, slot: slot, isAuto: false,
                                   createdAt: record.createdAt, frame: record.frame,
                                   byteCount: record.byteCount, coreId: record.coreId,
                                   coreVersion: record.coreVersion,
                                   label: record.label.isEmpty ? "old auto-save" : record.label,
                                   coreOptions: record.coreOptions)
        var updated = records.filter { $0.id != record.id && $0.id != kept.id }
        updated.append(kept)
        records = Self.sortedNewestFirst(updated)
        lastAutoSaveKey = nil
        thumbnailGeneration += 1
        if let failure = SaveStateDisk.writeIndex(records) {
            FeedbackCenter.step("saves: moved the old auto-save of \(gameId) to slot \(slot), "
                                + "but \(failure)")
        }
        refreshMissingCount()
        FeedbackCenter.step("saves: refused auto-save of \(gameId) (\(refusal.tag)) kept in slot \(slot)")
        let how: String
        switch refusal {
        case .coreMismatch:
            if CoreCatalog.core(id: record.coreId ?? "") == nil {
                how = "It won\u{2019}t load, because this version doesn\u{2019}t have its emulator "
                    + "any more, but your in-game saves are fine."
            } else {
                how = "It loads on \(coreName)."
            }
        case .versionMismatch:
            how = "It was made by an older \(coreName), so this one can't load it."
        case .settingsChanged:
            how = "It loads once you set \(coreName)'s settings back."
        case .payloadMissing:
            how = ""
        }
        return "\(entry.name) started fresh. Your old auto-save is in slot \(slot). \(how)"
    }

    /// The Pokémon Box is about to change this game's own save. Its auto-save holds the game's
    /// memory from before, and resuming it would bring the old save back (and write it over the
    /// change at the next save), so it is moved into the lowest free numbered slot, labelled, and
    /// kept. False when it can't be moved (every slot full): then the Box doesn't change the game.
    func setAsideAutoSaveForPokemonBox(entry: LibraryEntry) -> Bool {
        let gameId = Self.gameId(for: entry)
        guard let record = autoState(forGameId: gameId) else { return true }
        guard let slot = firstFreeSlot(forGameId: gameId) else { return false }
        let files = FileManager.default
        guard let source = SaveStateDisk.payloadURL(gameId: gameId, slot: record.slot, isAuto: true),
              let target = SaveStateDisk.payloadURL(gameId: gameId, slot: slot, isAuto: false),
              !files.fileExists(atPath: target.path),
              (try? files.moveItem(at: source, to: target)) != nil else {
            return false
        }
        if let oldThumb = SaveStateDisk.thumbnailURL(gameId: gameId, slot: record.slot, isAuto: true),
           let newThumb = SaveStateDisk.thumbnailURL(gameId: gameId, slot: slot, isAuto: false),
           files.fileExists(atPath: oldThumb.path) {
            try? files.moveItem(at: oldThumb, to: newThumb)
        }
        let kept = SaveStateRecord(gameId: gameId, slot: slot, isAuto: false,
                                   createdAt: record.createdAt, frame: record.frame,
                                   byteCount: record.byteCount, coreId: record.coreId,
                                   coreVersion: record.coreVersion,
                                   label: "before the Pokémon Box",
                                   coreOptions: record.coreOptions)
        var updated = records.filter { $0.id != record.id && $0.id != kept.id }
        updated.append(kept)
        records = Self.sortedNewestFirst(updated)
        lastAutoSaveKey = nil
        thumbnailGeneration += 1
        if let failure = SaveStateDisk.writeIndex(records) {
            FeedbackCenter.step("saves: moved the auto-save of \(gameId) to slot \(slot) for the "
                                + "Pokémon Box, but \(failure)")
        }
        refreshMissingCount()
        FeedbackCenter.step("saves: auto-save of \(gameId) kept in slot \(slot) before the Pokémon Box")
        return true
    }

    /// "FCEUmm" for "fceumm" ("FCEUmm (NES)" without the part in brackets), or the id itself.
    static func shortCoreName(_ coreId: String?) -> String {
        guard let coreId, !coreId.isEmpty else { return "its old core" }
        guard let name = CoreCatalog.core(id: coreId)?.displayName else { return coreId }
        if let bracket = name.range(of: " (") { return String(name[..<bracket.lowerBound]) }
        return name
    }

    // MARK: Deleting

    /// Deletes one state, payload first.
    ///
    /// The index is rewritten even when the payload could not be removed, because a record whose
    /// payload is stuck is worse than an orphaned file: the row would stay in the list and refuse
    /// every tap.
    func delete(_ record: SaveStateRecord) {
        let removed = SaveStateDisk.remove(gameId: record.gameId, slot: record.slot,
                                           isAuto: record.isAuto)
        SaveStateDisk.removeThumbnail(gameId: record.gameId, slot: record.slot,
                                      isAuto: record.isAuto)
        records = records.filter { $0.id != record.id }
        // The dedup key says "this frame's auto-save is on disk"; after a delete it no longer is,
        // so a paused game backgrounded at the same frame must write a fresh one.
        if record.isAuto { lastAutoSaveKey = nil }
        let indexFailure = SaveStateDisk.writeIndex(records)
        refreshMissingCount()

        if let indexFailure {
            report("deleted \(record.slotLabel.lowercased()) for \(record.gameId), but "
                   + indexFailure)
        } else if removed {
            report("deleted \(record.slotLabel.lowercased()) for \(record.gameId)")
        } else {
            report("removed \(record.slotLabel.lowercased()) for \(record.gameId) from the list; "
                   + "its file was already gone")
        }
    }

    /// Deletes every state for one game. Used by the detail sheet, and by the game delete path so
    /// that deleting a game does not leave its states behind claiming it still exists.
    func deleteAll(forGameId gameId: String) {
        let doomed = states(forGameId: gameId)
        guard !doomed.isEmpty else { return }
        for record in doomed {
            SaveStateDisk.remove(gameId: record.gameId, slot: record.slot, isAuto: record.isAuto)
            SaveStateDisk.removeThumbnail(gameId: record.gameId, slot: record.slot,
                                          isAuto: record.isAuto)
        }
        records = records.filter { $0.gameId != gameId }
        lastAutoSaveKey = nil
        let failure = SaveStateDisk.writeIndex(records)
        refreshMissingCount()
        if let failure {
            report("deleted \(doomed.count) state(s) for \(gameId), but \(failure)")
        } else {
            report("deleted \(doomed.count) state(s) for \(gameId)")
        }
    }

    /// Deletes everything, including payloads the index does not know about.
    ///
    /// The directory sweep is the point rather than a flourish: an interrupted write can leave a
    /// payload with no record, and a "delete everything" that left megabytes behind would be a
    /// button that does not do what it says.
    func deleteEverything() {
        let knownCount = records.count
        var files = 0
        var bytes: Int64 = 0
        for url in SaveStateDisk.payloadFiles() {
            let size = (try? url.resourceValues(forKeys: [.fileSizeKey]))?.fileSize ?? 0
            if (try? FileManager.default.removeItem(at: url)) != nil {
                files += 1
                bytes += Int64(size)
            }
        }
        // Thumbnails too; they are not counted as states.
        if let directory = SaveStateDisk.directory(),
           let contents = try? FileManager.default.contentsOfDirectory(
               at: directory, includingPropertiesForKeys: nil, options: [.skipsHiddenFiles]) {
            for url in contents where url.pathExtension == "png" {
                try? FileManager.default.removeItem(at: url)
            }
        }
        records = []
        missingPayloads = 0
        lastAutoSaveKey = nil
        let failure = SaveStateDisk.writeIndex(records)
        let orphans = files - knownCount
        var text = "deleted every save state: \(files) file(s), \(Self.byteText(bytes))"
        if orphans > 0 {
            text += ", including \(orphans) the list did not know about"
        }
        if let failure {
            text += ", but \(failure)"
        }
        report(text)
    }

    // MARK: Export and import

    /// Writes one state, with every fact the gate checks, to a `.continuumstate` file for the share
    /// sheet. Returns the file, or nil with the reason on the status line.
    ///
    /// The container is built by the engine (`packStateExport`), so the format is the same one an
    /// Android build will read.
    func exportFile(for record: SaveStateRecord) -> URL? {
        guard let payload = SaveStateDisk.read(gameId: record.gameId, slot: record.slot,
                                               isAuto: record.isAuto) else {
            report("export failed: \(SaveStateRefusal.payloadMissing.message)")
            return nil
        }
        let meta = StateExportRecord(
            gameId: record.gameId,
            coreId: record.coreId,
            coreVersion: record.coreVersion,
            byteCount: UInt64(payload.count),
            frame: record.frame,
            createdAt: record.createdAt.timeIntervalSince1970,
            slot: Int64(record.slot),
            label: record.label,
            // Nil stays nil: "not recorded" travels as not recorded, never as an empty map.
            coreOptions: record.coreOptions
        )
        // The slot's picture travels inside the file, so the slot it is imported into shows it at
        // once. A slot with no picture writes the same file older builds read.
        var picture: Data? = nil
        if let url = SaveStateDisk.thumbnailURL(gameId: record.gameId, slot: record.slot,
                                                isAuto: record.isAuto) {
            picture = try? Data(contentsOf: url)
        }
        let packed = packStateExportWithPicture(meta: meta, payload: payload, picture: picture)
        guard let directory = SaveStateDisk.exportDirectory() else {
            report("export failed: there is no temporary directory to write the file into")
            return nil
        }
        let stem = (record.gameId as NSString).deletingPathExtension
        let name = record.isAuto ? "\(stem) auto" : "\(stem) slot \(record.slot)"
        let url = directory.appendingPathComponent("\(Self.safeFileName(name)).continuumstate")
        do {
            try packed.write(to: url, options: .atomic)
        } catch {
            report("export failed: the file could not be written: \(error.localizedDescription)")
            return nil
        }
        report("exported \(record.displayName.lowercased()) for \(record.gameId), "
               + "\(SaveStates.byteText(Int64(packed.count)))")
        return url
    }

    /// A Game Boy save state from another emulator (SameBoy, BGB, Emulicious), which ends in
    /// "BESS": the shared layout cBoy can go on from. cBoy checks the game and the console itself
    /// when it loads. Nil for any other file.
    private static func foreignGameBoyState(_ data: Data, gameId: String) -> UnpackedStateExport? {
        guard data.count > 0xD0, data.suffix(4) == Data("BESS".utf8) else { return nil }
        let meta = StateExportRecord(
            gameId: gameId,
            coreId: "continuum_gb",
            coreVersion: nil,
            byteCount: UInt64(data.count),
            frame: 0,
            createdAt: 0,
            slot: 0,
            label: "from another emulator",
            coreOptions: nil
        )
        return UnpackedStateExport(meta: meta, payload: data, picture: nil)
    }

    /// Imports a `.continuumstate` file into the first free slot of `gameId`.
    ///
    /// THE SAME GATE AS EVERY OTHER STATE. The import stores the core id, core version, core
    /// options and length the file carries, exactly as a state saved on this device stores them,
    /// so `refusal(for:)` checks it on load with nothing special-cased. When that game is running
    /// right now the gate is also run immediately, so the answer to "will this load" is on screen
    /// at once.
    ///
    /// Refused outright when the file belongs to a different game: two games on the same core pass
    /// every other check, and that is the one mix-up the gate cannot see.
    @discardableResult
    func importState(_ data: Data, named fileName: String, intoGameId gameId: String) -> Bool {
        let unpacked: UnpackedStateExport
        do {
            unpacked = try unpackStateExport(bytes: data)
        } catch {
            guard let foreign = Self.foreignGameBoyState(data, gameId: gameId) else {
                report("import failed: \(fileName): \(error)")
                return false
            }
            unpacked = foreign
        }
        let meta = unpacked.meta
        guard meta.gameId == gameId else {
            report("import refused: that state belongs to \(meta.gameId), not \(gameId). Open "
                   + "that game's slots to import it.")
            return false
        }
        guard let slot = firstFreeSlot(forGameId: gameId) else {
            report("import refused: all \(Self.slotCount) slots for \(gameId) are full; delete one "
                   + "first")
            return false
        }
        if let failure = SaveStateDisk.write(unpacked.payload, gameId: gameId, slot: slot,
                                             isAuto: false) {
            report("import failed: the state for \(gameId) was not kept: \(failure)")
            return false
        }
        let record = SaveStateRecord(
            gameId: gameId,
            slot: slot,
            isAuto: false,
            createdAt: meta.createdAt > 0 ? Date(timeIntervalSince1970: meta.createdAt) : Date(),
            frame: meta.frame,
            byteCount: unpacked.payload.count,
            coreId: meta.coreId,
            coreVersion: meta.coreVersion,
            label: meta.label.isEmpty ? "imported" : meta.label,
            // The settings it was saved under, so `settingsDifference` checks it exactly as it
            // checks a state that never left. Nil from a file written before exports carried them,
            // which is checked like any other record that did not store them.
            coreOptions: meta.coreOptions
        )
        var updated = records.filter { $0.id != record.id }
        updated.append(record)
        records = Self.sortedNewestFirst(updated)
        if let failure = SaveStateDisk.writeIndex(records) {
            report("imported into \(record.slotLabel.lowercased()), but \(failure), so it will not "
                   + "survive a relaunch")
            return false
        }
        refreshMissingCount()
        // The picture the file carried, if it is one. Checked by decoding it, so a damaged picture
        // costs only the picture; a file with none gets one the first time the slot is loaded.
        SaveStateDisk.removeThumbnail(gameId: gameId, slot: slot, isAuto: false)
        if let picture = unpacked.picture, UIImage(data: picture) != nil {
            SaveStateDisk.writeThumbnail(picture, gameId: gameId, slot: slot, isAuto: false)
            thumbnailGeneration += 1
        }
        var text = "imported \(fileName) into \(record.slotLabel.lowercased()) for "
            + "\(gameId), written by \(record.coreLine)"
        if let entry = runningEntry(), Self.gameId(for: entry) == gameId,
           let refusal = refusal(for: record) {
            text += ". It will not load into the game running now (\(refusal.tag)): "
                + refusal.message
        }
        report(text)
        return true
    }

    // MARK: Battery saves

    /// Puts the game's stored battery save back into its save RAM. Called by the launch path right
    /// after the game boots and before the first frame, which is when a frontend has to do it.
    ///
    /// Written to `line` and not the status line on success, because the launch path's own line
    /// follows; a failure is said on the status line, since a game that boots without its save
    /// looks exactly like lost progress.
    func restoreBatterySave(for entry: LibraryEntry) {
        let gameId = Self.gameId(for: entry)
        batteryRestoreFailedFor = nil
        guard let url = SaveStateDisk.batteryURL(gameId: gameId) else { return }
        // The folder the cores are given as their system and save folder (EngineHost's
        // `systemDirectory`), where Mesen kept NES saves as <game>.sav and the Sega CD's backup
        // RAM was kept as scd_U/E/J.brm. The engine picks those up when they are newer.
        let supportDir = FileManager.default.urls(for: .applicationSupportDirectory,
                                                  in: .userDomainMask).first?.path ?? ""
        do {
            if let bytes = try engine.loadBatterySaveFileMigrating(path: url.path, supportDir: supportDir) {
                line = "battery save: restored \(SaveStates.byteText(Int64(bytes))) for \(gameId)"
            }
        } catch {
            // Never write this session's (blank) save RAM over the file that failed to load:
            // the exit and timer flushes used to do exactly that, destroying the save.
            batteryRestoreFailedFor = gameId
            report("the battery save for \(gameId) was not restored: \(error). It is kept as it "
                   + "is on disk and will not be overwritten this session.")
        }
    }

    /// Writes the running game's battery save to disk. Synchronous for the same reason the
    /// auto-save is: it runs while the app is being put away.
    private var batteryTimer: Timer?

    /// A game whose auto-save must NOT be overwritten this session, because it was never
    /// loaded: a PSP resume still waiting for PPSSPP's GPU, or one skipped by the crash guard.
    /// Without this, leaving (or backgrounding) during that window wrote the fresh boot over
    /// the player's progress. Cleared by `stopSession` via `sessionEnded()`.
    var autoSaveHeldFor: String?

    func sessionEnded() { autoSaveHeldFor = nil }
    private var batteryRestoreFailedFor: String?

    func persistBatterySave(reason: String) {
        guard let entry = runningEntry() else { return }
        let gameId = Self.gameId(for: entry)
        guard batteryRestoreFailedFor != gameId else { return }
        // After joining someone else's online game the running save RAM is THEIRS (the host's
        // state replaced this game). Writing it would replace this player's own in-game save,
        // which leaving the game (stopSession) did every time. Same rule as the auto-save.
        guard host?.suppressAutoSave != true else { return }
        guard let url = SaveStateDisk.batteryURL(gameId: gameId) else { return }
        do {
            let bytes = try engine.persistBatterySave(path: url.path)
            if bytes > 0 {
                line = "battery save: wrote \(SaveStates.byteText(Int64(bytes))) for \(gameId) "
                    + "(\(reason))"
            }
        } catch {
            report("the battery save for \(gameId) was not written: \(error)")
        }
    }

    /// Whether a battery save is stored for this game.
    func hasBatterySave(for entry: LibraryEntry) -> Bool {
        guard let url = SaveStateDisk.batteryURL(gameId: Self.gameId(for: entry)) else {
            return false
        }
        return FileManager.default.fileExists(atPath: url.path)
    }

    /// The game's battery save as a `<name>.srm` file for the share sheet, the name every other
    /// libretro frontend uses. Read live from the running game when it is running, so the export
    /// is the save as it is now and not as it was at the last write.
    func exportBatteryFile(for entry: LibraryEntry) -> URL? {
        let gameId = Self.gameId(for: entry)
        var data: Data?
        if let running = runningEntry(), Self.gameId(for: running) == gameId {
            // A core can show no save RAM yet (Gearsystem until a game switches its cart RAM on):
            // then the file on disk is the save.
            if let live = try? engine.batterySave(), !live.isEmpty {
                data = live
            } else if let url = SaveStateDisk.batteryURL(gameId: gameId) {
                data = try? Data(contentsOf: url)
            }
        } else if let url = SaveStateDisk.batteryURL(gameId: gameId) {
            data = try? Data(contentsOf: url)
        }
        guard let data, !data.isEmpty else {
            report("\(gameId) has no battery save yet. Save in the game's own menu first; not "
                   + "every game can.")
            return nil
        }
        guard let directory = SaveStateDisk.exportDirectory() else {
            report("battery save export failed: no temporary directory")
            return nil
        }
        let stem = (gameId as NSString).deletingPathExtension
        let url = directory.appendingPathComponent("\(Self.safeFileName(stem)).srm")
        do {
            try data.write(to: url, options: .atomic)
        } catch {
            report("battery save export failed: \(error.localizedDescription)")
            return nil
        }
        report("exported the battery save for \(gameId), \(SaveStates.byteText(Int64(data.count)))")
        return url
    }

    /// Replaces a game's battery save with a `.srm` file.
    ///
    /// The save it replaces is copied to Files, Continuum, Older copies first (a running game's
    /// save is written out before that, so its latest progress is in the copy), and if that copy
    /// can't be made nothing is changed. When the game is running the bytes go straight into its
    /// save RAM (the engine refuses a file larger than the cartridge's RAM, which is almost always
    /// a different game's save), and the game has to be reset to notice, because a game reads its
    /// battery RAM when it boots.
    @discardableResult
    func importBatterySave(_ data: Data, named fileName: String, for entry: LibraryEntry) -> Bool {
        let gameId = Self.gameId(for: entry)
        guard let target = SaveStateDisk.batteryURL(gameId: gameId) else {
            report("battery save import failed: no Application Support directory")
            return false
        }
        guard !data.isEmpty else {
            report("battery save import refused: \(fileName) is empty")
            return false
        }
        let running = runningEntry().map { Self.gameId(for: $0) == gameId } ?? false
        // The game's progress since the last write, onto the file the copy is made of.
        if running { persistBatterySave(reason: "before an import") }
        let kept: URL?
        do {
            kept = try SaveFolders.keepBeforeImport(target, incoming: data, folder: "BatterySaves")
        } catch {
            report("battery save import stopped for \(gameId). \(SaveFolders.notKeptLine)")
            return false
        }
        if running {
            do {
                _ = try engine.restoreBatterySave(data: data)
                if batteryRestoreFailedFor == gameId { batteryRestoreFailedFor = nil }
            } catch {
                // Nothing was replaced, so the copy just made is the same as the save still here.
                if let kept { try? FileManager.default.removeItem(at: kept) }
                report("battery save import refused: \(error)")
                return false
            }
        }
        do {
            try data.write(to: target, options: .atomic)
        } catch {
            report("battery save import failed: it could not be written: "
                   + error.localizedDescription)
            return false
        }
        let keptText = kept != nil ? " \(SaveFolders.keptLine)" : ""
        if running {
            report("imported the battery save for \(gameId). Reset the game so it reads it."
                   + keptText)
        } else {
            report("imported the battery save for \(gameId); the game reads it the next time it "
                   + "starts." + keptText)
        }
        return true
    }

    /// A filename that the Files app and every other OS will accept.
    private static func safeFileName(_ name: String) -> String {
        let banned = CharacterSet(charactersIn: "/\\:?%*|\"<>")
        let cleaned = name.unicodeScalars.map { banned.contains($0) ? "_" : String($0) }.joined()
        return cleaned.isEmpty ? "save" : cleaned
    }

    // MARK: Read-outs

    /// What is stored, for the Settings screen. Read from the index rather than from the disk, so
    /// drawing it costs nothing.
    var storageLine: String {
        guard !records.isEmpty else { return "no save states stored yet" }
        let bytes = records.reduce(Int64(0)) { $0 + Int64(max(0, $1.byteCount)) }
        let autoCount = records.filter { $0.isAuto }.count
        var parts = [
            "\(records.count) state(s) for \(gameCount) game(s)",
            Self.byteText(bytes),
            "\(autoCount) auto-save(s)",
        ]
        if missingPayloads > 0 {
            parts.append("\(missingPayloads) payload(s) missing")
        }
        return parts.joined(separator: " \u{00B7} ")
    }

    /// One line for the diagnostics HUD. Short, because it shares a strip.
    var diagnosticLine: String {
        var parts = ["states \(records.count)"]
        parts.append(autoSavesEnabled ? "autosave on" : "autosave off")
        parts.append(resumesAutomatically ? "resume on" : "resume off")
        if missingPayloads > 0 {
            parts.append("\(missingPayloads) missing")
        }
        if let entry = host?.activeEntry, hasAutoState(for: entry) {
            parts.append("auto-save present")
        }
        return parts.joined(separator: " | ")
    }

    static func byteText(_ bytes: Int64) -> String {
        if bytes <= 0 { return "0 KB" }
        let megabytes = Double(bytes) / (1024.0 * 1024.0)
        if megabytes >= 1.0 { return String(format: "%.1f MB", megabytes) }
        return String(format: "%.0f KB", Double(bytes) / 1024.0)
    }

    // MARK: Plumbing

    /// The running game, or nil. Asked of the host rather than tracked here, so there is one answer
    /// to "what is running" in the app and it is the one the launch path set.
    private func runningEntry() -> LibraryEntry? {
        guard let host, host.running else { return nil }
        return host.activeEntry
    }

    /// Puts a sentence on both lines, for a screen that has something to say about the store (a
    /// cancelled picker, a tap on an empty slot with no game running).
    func reportOnly(_ text: String) {
        report(text)
    }

    /// Writes this object's read-out, and the host's status line unless told not to.
    ///
    /// Both, rather than one: the status line is what a player is looking at during a game and is
    /// overwritten by the next thing that happens, while `line` survives to be read in Settings.
    private func report(_ text: String, announce: Bool = true) {
        line = text
        if announce {
            host?.status = text
        }
    }
}
