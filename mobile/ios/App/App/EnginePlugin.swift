import Capacitor

/// The ranking on the phone itself, without a server. Each answer is {json: "..."}; the text holds an "error" when something went wrong.
/// See engine/src/phone.rs.
@objc(EnginePlugin)
class EnginePlugin: CAPPlugin, CAPBridgedPlugin {
    let identifier = "EnginePlugin"
    let jsName = "Engine"
    let pluginMethods: [CAPPluginMethod] = [
        CAPPluginMethod(name: "refresh", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "request", returnType: CAPPluginReturnPromise)
    ]
    private let ranking = DispatchQueue(label: "engine.ranking", qos: .userInitiated)
    /// Stories can be read while a new ranking is made.
    private let reading = DispatchQueue(label: "engine.reading", qos: .userInitiated)

    @objc func refresh(_ call: CAPPluginCall) { answer(call, ranking, newsmetric_refresh) }
    @objc func request(_ call: CAPPluginCall) {
        let (path, body) = (call.getString("path") ?? "", call.getString("body") ?? "")
        answer(call, reading) { newsmetric_request($0, path, body) }
    }

    private func answer(_ call: CAPPluginCall, _ worker: DispatchQueue, _ work: @escaping (UnsafePointer<CChar>) -> UnsafeMutablePointer<CChar>) {
        worker.async {
            do {
                let text = work(try Self.database())
                defer { newsmetric_free(text) }
                call.resolve(["json": String(cString: text)])
            } catch {
                call.reject(error.localizedDescription)
            }
        }
    }

    /// The news can be fetched again, so it stays out of the phone's backup.
    private static func database() throws -> String {
        var folder = try FileManager.default.url(for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
            .appendingPathComponent("news", isDirectory: true)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try folder.setResourceValues(values)
        return folder.appendingPathComponent("news.db").path
    }
}

class PageController: CAPBridgeViewController {
    override func capacitorDidLoad() {
        bridge?.registerPluginInstance(EnginePlugin())
    }
}
