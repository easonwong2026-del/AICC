import Combine
import CryptoKit
import Foundation
import XCTest
@testable import AICCCore

private enum StubUpdateError: Error {
    case failed
}

private final class StubUpdateSession: UpdateURLSession, @unchecked Sendable {
    let result: Result<(Data, URLResponse), Error>
    private let lock = NSLock()
    private var recordedRequests: [URLRequest] = []

    var requests: [URLRequest] {
        lock.withLock { recordedRequests }
    }

    init(result: Result<(Data, URLResponse), Error>) {
        self.result = result
    }

    func data(for request: URLRequest) async throws -> (Data, URLResponse) {
        lock.withLock { recordedRequests.append(request) }
        return try result.get()
    }
}

private final class BlockingUpdateSession: UpdateURLSession, @unchecked Sendable {
    private let lock = NSLock()
    private var count = 0
    private var continuation: CheckedContinuation<(Data, URLResponse), Error>?

    var requestCount: Int {
        lock.lock()
        defer { lock.unlock() }
        return count
    }

    func data(for _: URLRequest) async throws -> (Data, URLResponse) {
        try await withCheckedThrowingContinuation {
            (continuation: CheckedContinuation<(Data, URLResponse), Error>) in
            lock.lock()
            count += 1
            self.continuation = continuation
            lock.unlock()
        }
    }

    func finish(data: Data, response: URLResponse) {
        lock.lock()
        let active = continuation
        continuation = nil
        lock.unlock()
        active?.resume(returning: (data, response))
    }

    func fail(with error: Error) {
        lock.lock()
        let active = continuation
        continuation = nil
        lock.unlock()
        active?.resume(throwing: error)
    }
}

private final class StubDownloadProtocol: URLProtocol, @unchecked Sendable {
    static let payload = Data("mock DMG contents".utf8)
    static let sha256 = SHA256.hash(data: payload).map { String(format: "%02x", $0) }.joined()

    static func makeSession() -> URLSession {
        let configuration = URLSessionConfiguration.ephemeral
        configuration.protocolClasses = [StubDownloadProtocol.self]
        configuration.timeoutIntervalForResource = 5
        return URLSession(configuration: configuration)
    }

    override class func canInit(with request: URLRequest) -> Bool { true }

    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }

    override func startLoading() {
        guard let url = request.url, let client else { return }
        if let redirectHost = url.query {
            let destination = URL(string: "https://\(redirectHost)/redirected.dmg")!
            let response = HTTPURLResponse(
                url: url, statusCode: 302, httpVersion: "HTTP/1.1",
                headerFields: ["Location": destination.absoluteString]
            )!
            client.urlProtocol(self, wasRedirectedTo: URLRequest(url: destination), redirectResponse: response)
            client.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
            client.urlProtocolDidFinishLoading(self)
            return
        }
        let response = HTTPURLResponse(
            url: url, statusCode: 200, httpVersion: "HTTP/1.1", headerFields: ["Content-Length": "1"]
        )!
        client.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
        if url.path.hasPrefix("/pending/") {
            client.urlProtocol(self, didLoad: Data(repeating: 1, count: 256 * 1024))
            return
        }
        client.urlProtocol(self, didLoad: Self.payload.prefix(4))
        client.urlProtocol(self, didLoad: Self.payload.dropFirst(4))
        client.urlProtocolDidFinishLoading(self)
    }

    override func stopLoading() {}
}

@MainActor
final class UpdateServiceTests: XCTestCase {
    func testAppVersionInfoReadsBundleKeysAndFallsBackSafely() {
        let loaded = AppVersionInfo(infoDictionary: [
            "CFBundleShortVersionString": "2.5.0",
            "CFBundleVersion": "4"
        ])
        XCTAssertEqual(loaded.shortVersion, "2.5.0")
        XCTAssertEqual(loaded.version, "2.5.0")
        XCTAssertEqual(loaded.build, "4")
        XCTAssertEqual(loaded.buildVersion, "4")
        XCTAssertEqual(loaded.numericBuild, 4)
        XCTAssertEqual(loaded.displayText, "v2.5.0 (Build 4)")

        let missing = AppVersionInfo(infoDictionary: [:])
        XCTAssertEqual(missing.shortVersion, AppVersionInfo.fallbackValue)
        XCTAssertEqual(missing.build, AppVersionInfo.fallbackValue)
        XCTAssertNil(missing.numericBuild)
        XCTAssertEqual(missing.displayText, AppVersionInfo.fallbackValue)

        let blank = AppVersionInfo(shortVersion: "  ", build: "")
        XCTAssertEqual(blank, missing)
    }

    func testSemanticVersionComparisonHandlesNumericAndPrereleaseOrdering() {
        XCTAssertLessThan(SemanticVersion("2.5.0")!, SemanticVersion("2.5.1")!)
        XCTAssertLessThan(SemanticVersion("2.5.9")!, SemanticVersion("2.5.10")!)
        XCTAssertEqual(SemanticVersion("2.5.0")!, SemanticVersion("v2.5.0")!)
        XCTAssertEqual(SemanticVersion("V2.5.0")!, SemanticVersion("2.5.0")!)
        XCTAssertGreaterThan(SemanticVersion("2.6.0")!, SemanticVersion("2.5.10")!)
        XCTAssertLessThan(SemanticVersion("2.5.1-beta")!, SemanticVersion("2.5.1")!)
        XCTAssertLessThan(SemanticVersion("2.5.1-alpha.9")!, SemanticVersion("2.5.1-alpha.10")!)
        XCTAssertLessThan(SemanticVersion("2.5.1-alpha")!, SemanticVersion("2.5.1-beta")!)
        XCTAssertEqual(SemanticVersion("2.5.0+build-1")!, SemanticVersion("2.5.0+build-2")!)
        XCTAssertNotNil(SemanticVersion("1.0.0-0"))
        XCTAssertNil(SemanticVersion("2.5"))
        XCTAssertNil(SemanticVersion("not-a-version"))
        XCTAssertNil(SemanticVersion("2.05.0"))
        // SemVer 2.0.0 §9: numeric prerelease identifiers MUST NOT include leading zeroes.
        XCTAssertNil(SemanticVersion("1.0.0-01"))
        XCTAssertNil(SemanticVersion("1.0.0-alpha.01"))
    }

    func testSemanticVersionComparisonRejectsInvalidInput() {
        XCTAssertEqual(SemanticVersion("2.5.0"), SemanticVersion("v2.5.0"))
        XCTAssertGreaterThan(SemanticVersion("2.5.10")!, SemanticVersion("2.5.9")!)
        XCTAssertNil(SemanticVersion("invalid"))
        XCTAssertTrue(SemanticVersion("2.5.1")! > SemanticVersion("2.5.0")!)
        XCTAssertFalse(SemanticVersion("invalid").map { $0 > SemanticVersion("2.5.0")! } ?? false)
    }

    func testSystemVersionParsingAndComparison() {
        XCTAssertEqual(SystemVersion("14"), SystemVersion(major: 14, minor: 0, patch: 0))
        XCTAssertEqual(SystemVersion("14.0"), SystemVersion(major: 14, minor: 0, patch: 0))
        XCTAssertLessThan(SystemVersion("14.6")!, SystemVersion("15.0")!)
        XCTAssertLessThan(SystemVersion("14.6")!, SystemVersion("14.6.1")!)
        XCTAssertNil(SystemVersion(""))
        XCTAssertNil(SystemVersion("14.x"))
        XCTAssertNil(SystemVersion("14.0.1.2"))
    }

    func testUpdateCheckStateCasesRemainEquatable() {
        let info = UpdateInfo(version: "2.5.1", build: "5")
        XCTAssertEqual(UpdateCheckState.idle, .idle)
        XCTAssertEqual(UpdateCheckState.checking, .checking)
        XCTAssertEqual(UpdateCheckState.upToDate, .upToDate)
        XCTAssertEqual(UpdateCheckState.updateAvailable(info), .updateAvailable(info))
        XCTAssertEqual(
            UpdateCheckState.incompatibleSystem(info, requiredVersion: "15.0"),
            .incompatibleSystem(info, requiredVersion: "15.0")
        )
        XCTAssertEqual(UpdateCheckState.failed("network"), .failed("network"))
        XCTAssertEqual(UpdateCheckState.notConfigured, .notConfigured)
    }

    func testManifestConfigurationOnlyAcceptsHTTPSAndGatesEnvironmentOverride() {
        let https = UpdateManifestConfiguration.manifestURL(
            environment: [UpdateManifestConfiguration.environmentKey: " https://updates.example.test/aicc.json "],
            allowEnvironmentOverride: true
        )
        XCTAssertEqual(https?.scheme, "https")

        let blockedInRelease = UpdateManifestConfiguration.manifestURL(
            environment: [UpdateManifestConfiguration.environmentKey: "https://updates.example.test/aicc.json"],
            allowEnvironmentOverride: false
        )
        XCTAssertNil(blockedInRelease)

        let http = UpdateManifestConfiguration.manifestURL(
            environment: [UpdateManifestConfiguration.environmentKey: "http://updates.example.test/aicc.json"],
            allowEnvironmentOverride: true
        )
        XCTAssertNil(http)
        XCTAssertNil(UpdateManifestConfiguration.httpsURL("https://user:secret@example.test/manifest.json"))
    }

    func testNotConfiguredDoesNotMakeARequest() async {
        let service = UpdateService(
            currentVersion: AppVersionInfo(shortVersion: "2.5.0", build: "4"),
            manifestURL: nil
        )

        XCTAssertEqual(service.state, .notConfigured)
        let state = await service.checkForUpdates()

        XCTAssertEqual(state, .notConfigured)
        XCTAssertEqual(service.state, .notConfigured)
    }

    func testNonHTTPSManifestIsRejectedBeforeNetworkRequest() async {
        let session = StubUpdateSession(result: .success((Data(), response(url: "https://updates.example.test/manifest.json"))))
        let service = UpdateService(
            currentVersion: AppVersionInfo(shortVersion: "2.5.0", build: "4"),
            manifestURL: URL(string: "http://updates.example.test/manifest.json"),
            session: session
        )

        let state = await service.checkForUpdates()

        XCTAssertEqual(state, .failed("更新源地址无效"))
        XCTAssertTrue(session.requests.isEmpty)
    }

    func testInvalidCurrentVersionFailsBeforeNetworkRequest() async {
        let session = StubUpdateSession(result: .success((Data(), response(url: "https://updates.example.test/manifest.json"))))
        let service = UpdateService(
            currentVersion: AppVersionInfo(shortVersion: nil, build: nil),
            manifestURL: URL(string: "https://updates.example.test/manifest.json"),
            session: session
        )

        let state = await service.checkForUpdates()

        XCTAssertEqual(state, .failed("当前应用版本不可用"))
        XCTAssertTrue(session.requests.isEmpty)
    }

    func testSuccessfulManifestReportsUpdateAvailableWithoutAuthorization() async throws {
        let data = try JSONSerialization.data(withJSONObject: [
            "version": "2.5.1",
            "build": "5",
            "minimumSystemVersion": "14.0",
            "downloadURL": "https://updates.example.test/AICC-2.5.1.dmg",
            "releaseNotesURL": "https://updates.example.test/releases/2.5.1",
            "publishedAt": "2026-08-03T00:00:00Z"
        ])
        let session = StubUpdateSession(
            result: .success((data, response(url: "https://updates.example.test/manifest.json")))
        )
        let service = UpdateService(
            currentVersion: AppVersionInfo(shortVersion: "2.5.0", build: "4"),
            currentSystemVersion: SystemVersion(major: 14, minor: 5),
            manifestURL: URL(string: "https://updates.example.test/manifest.json"),
            session: session,
            timeoutInterval: 2
        )

        let state = await service.checkForUpdates()

        guard case .updateAvailable(let info) = state else {
            return XCTFail("Expected an available update, got \(state)")
        }
        XCTAssertEqual(info.version, "2.5.1")
        XCTAssertEqual(info.formattedPublishedDate, "2026-08-03")
        XCTAssertNil(info.sha256)
        XCTAssertNil(info.releaseSummary)
        XCTAssertEqual(session.requests.count, 1)
        XCTAssertEqual(session.requests.first?.httpMethod, "GET")
        XCTAssertEqual(session.requests.first?.value(forHTTPHeaderField: "Accept"), "application/json")
        XCTAssertNil(session.requests.first?.value(forHTTPHeaderField: "Authorization"))
        XCTAssertEqual(session.requests.first?.timeoutInterval, 2)
    }

    func testForwardCompatibleManifestIgnoresUnknownFieldsAndParsesOptionalMetadata() async throws {
        let sha256 = "ffddc02cdba58a87b798b17400600281d77f341152a9c0af9621e613d90bd3b4"
        let summary = "控制台交互修复与 Magpie 借用授权 401 兜底优化版本（合并 PR #132）。存储结构、RPC 协议与授权优先级均未改动。"
        let data = try JSONSerialization.data(withJSONObject: [
            "version": "2.15.1",
            "build": "30",
            "minimumSystemVersion": "14.0",
            "downloadURL": "https://github.com/easonwong2026-del/AICC/releases/download/v2.15.1/AICC-2.15.1.dmg",
            "releaseNotesURL": "https://github.com/easonwong2026-del/AICC/releases/tag/v2.15.1",
            "sha256": sha256,
            "releaseSummary": summary,
            "edSignature": "future-signature-field",
            "rolloutPercent": 100
        ])
        let session = StubUpdateSession(
            result: .success((data, response(url: "https://raw.githubusercontent.com/easonwong2026-del/AICC/main/updates/aicc-update.json")))
        )
        let service = UpdateService(
            currentVersion: AppVersionInfo(shortVersion: "2.5.0", build: "4"),
            currentSystemVersion: SystemVersion(major: 15, minor: 0),
            manifestURL: URL(string: "https://raw.githubusercontent.com/easonwong2026-del/AICC/main/updates/aicc-update.json"),
            session: session
        )

        let state = await service.checkForUpdates()

        guard case .updateAvailable(let info) = state else {
            return XCTFail("Expected forward-compatible update, got \(state)")
        }
        XCTAssertEqual(info.version, "2.15.1")
        XCTAssertEqual(info.sha256, sha256)
        XCTAssertEqual(info.releaseSummary, summary)
    }

    func testManifestSHA256NormalizesUppercaseAndRejectsMalformedValues() async throws {
        let valid = String(repeating: "a1", count: 32)
        let manifestURL = URL(string: "https://updates.example.test/manifest.json")!
        let malformed: [Any] = [
            "", String(valid.dropLast()), valid + "0", "g" + String(valid.dropFirst()),
            " " + valid, NSNull(), 123,
        ]
        for candidate in [valid, valid.uppercased()] as [Any] + malformed {
            let data = try JSONSerialization.data(withJSONObject: ["version": "2.5.1", "sha256": candidate])
            let session = StubUpdateSession(
                result: .success((data, response(url: manifestURL.absoluteString)))
            )
            let service = UpdateService(
                currentVersion: AppVersionInfo(shortVersion: "2.5.0", build: "4"),
                manifestURL: manifestURL,
                session: session
            )

            let state = await service.checkForUpdates()

            if let value = candidate as? String, [valid, valid.uppercased()].contains(value) {
                XCTAssertEqual(state, .updateAvailable(UpdateInfo(version: "2.5.1", sha256: valid)))
            } else {
                XCTAssertEqual(state, .failed("更新清单格式无效"), "Accepted \(candidate)")
            }
        }
    }

    func testVerifiedDownloadWritesTemporaryFileAndRevealsIt() async throws {
        var revealed: [URL] = []
        let service = makeDownloadService { revealed.append($0) }
        defer { service.cancelUpdateDownload() }
        let info = UpdateInfo(
            version: "2.5.1",
            downloadURL: URL(string: "https://updates.example.test/.AICC%3A%5CTest.dmg"),
            sha256: StubDownloadProtocol.sha256
        )

        await service.downloadUpdate(info)

        guard case .ready(let fileURL) = service.downloadState else {
            return XCTFail("Expected a verified file, got \(service.downloadState)")
        }
        let directory = fileURL.deletingLastPathComponent()
        XCTAssertEqual(directory.deletingLastPathComponent().standardizedFileURL.path,
                       FileManager.default.temporaryDirectory.standardizedFileURL.path)
        XCTAssertEqual(fileURL.lastPathComponent, "AICC__Test.dmg")
        let data = try Data(contentsOf: fileURL)
        XCTAssertEqual(SHA256.hash(data: data), SHA256.hash(data: StubDownloadProtocol.payload))
        XCTAssertNotNil(try fileURL.resourceValues(forKeys: [.quarantinePropertiesKey]).quarantineProperties)
        XCTAssertEqual(revealed, [fileURL])
        XCTAssertEqual(service.state, .idle)

        service.cancelUpdateDownload()
        XCTAssertEqual(service.downloadState, .idle)
        XCTAssertFalse(FileManager.default.fileExists(atPath: directory.path))
    }

    func testDownloadHashMismatchRemovesFileWithoutRevealingIt() async throws {
        let service = makeDownloadService { _ in XCTFail("Revealed an unverified file") }
        defer { service.cancelUpdateDownload() }
        let fileName = "\(UUID().uuidString).dmg"
        let info = UpdateInfo(
            version: "2.5.1",
            downloadURL: URL(string: "https://updates.example.test/\(fileName)"),
            sha256: String(repeating: "0", count: 64)
        )
        var candidate: URL?
        let observer = service.$downloadState.sink { state in
            guard state == .verifying else { return }
            candidate = self.temporaryDownload(named: fileName)
        }
        defer { observer.cancel() }

        await service.downloadUpdate(info)

        XCTAssertEqual(service.downloadState, .failed("安装包校验失败，请到 Release 页面手动下载"))
        let fileURL = try XCTUnwrap(candidate)
        XCTAssertFalse(FileManager.default.fileExists(atPath: fileURL.deletingLastPathComponent().path))
    }

    func testDownloadByteLimitCountsActualBytesEvenWithSmallContentLength() async {
        let service = makeDownloadService(byteLimit: 5) { _ in XCTFail("Revealed an oversized file") }
        let info = UpdateInfo(
            version: "2.5.1",
            downloadURL: URL(string: "https://updates.example.test/AICC.dmg"),
            sha256: StubDownloadProtocol.sha256
        )

        await service.downloadUpdate(info)

        XCTAssertEqual(service.downloadState, .failed("安装包体积超出 200 MB 限制"))
    }

    func testDownloadRejectsHTTPAndRedirectToUntrustedHost() async {
        var revealed: [URL] = []
        let service = makeDownloadService { revealed.append($0) }
        defer { service.cancelUpdateDownload() }
        let http = UpdateInfo(
            version: "2.5.1",
            downloadURL: URL(string: "http://updates.example.test/AICC.dmg"),
            sha256: StubDownloadProtocol.sha256
        )
        let redirect = UpdateInfo(
            version: "2.5.1",
            downloadURL: URL(string: "https://updates.example.test/AICC.dmg?untrusted.example.net"),
            sha256: StubDownloadProtocol.sha256
        )
        let trustedRedirect = UpdateInfo(
            version: "2.5.1",
            downloadURL: URL(string: "https://updates.example.test/AICC.dmg?release-assets.githubusercontent.com"),
            sha256: StubDownloadProtocol.sha256
        )

        await service.downloadUpdate(http)
        XCTAssertEqual(service.downloadState, .failed("安装包下载地址无效"))

        await service.downloadUpdate(redirect)
        XCTAssertEqual(service.downloadState, .failed("更新服务器返回 HTTP 302"))
        XCTAssertTrue(revealed.isEmpty)

        await service.downloadUpdate(trustedRedirect)
        guard case .ready(let fileURL) = service.downloadState else {
            return XCTFail("Expected the GitHub CDN redirect to succeed, got \(service.downloadState)")
        }
        XCTAssertEqual(revealed, [fileURL])
    }

    func testCancelRemovesPartialDownloadAndDuplicateClickDoesNotStartAnother() async throws {
        let service = makeDownloadService { _ in XCTFail("Revealed a canceled file") }
        defer { service.cancelUpdateDownload() }
        let fileName = "\(UUID().uuidString).dmg"
        let pending = UpdateInfo(
            version: "2.5.1",
            downloadURL: URL(string: "https://updates.example.test/pending/\(fileName)"),
            sha256: StubDownloadProtocol.sha256
        )
        let duplicate = UpdateInfo(
            version: "2.5.1",
            downloadURL: URL(string: "https://updates.example.test/duplicate.dmg"),
            sha256: StubDownloadProtocol.sha256
        )
        let download = Task { await service.downloadUpdate(pending) }
        while service.downloadState == .idle || service.downloadState == .downloading(receivedBytes: 0) {
            try await Task.sleep(for: .milliseconds(10))
        }
        let candidate = try XCTUnwrap(temporaryDownload(named: fileName))

        await service.downloadUpdate(duplicate)
        guard case .downloading = service.downloadState else {
            return XCTFail("Expected the original download to remain in progress")
        }
        service.cancelUpdateDownload()
        await download.value

        XCTAssertEqual(service.downloadState, .idle)
        XCTAssertFalse(FileManager.default.fileExists(atPath: candidate.deletingLastPathComponent().path))
    }

    func testSameVersionHigherBuildReportsUpdateAvailable() async throws {
        let data = Data(#"{"version":"2.14.1","build":"29"}"#.utf8)
        let session = StubUpdateSession(
            result: .success((data, response(url: "https://updates.example.test/manifest.json")))
        )
        let service = UpdateService(
            currentVersion: AppVersionInfo(shortVersion: "2.14.1", build: "28"),
            currentSystemVersion: SystemVersion(major: 15, minor: 0),
            manifestURL: URL(string: "https://updates.example.test/manifest.json"),
            session: session
        )

        let state = await service.checkForUpdates()
        guard case .updateAvailable(let info) = state else {
            return XCTFail("Expected build update to be available, got \(state)")
        }
        XCTAssertEqual(info.build, "29")
    }

    func testMinimumSystemVersionBlocksIncompatibleOS() async throws {
        let data = Data(#"{"version":"3.0.0","build":"40","minimumSystemVersion":"16.0"}"#.utf8)
        let session = StubUpdateSession(
            result: .success((data, response(url: "https://updates.example.test/manifest.json")))
        )
        let service = UpdateService(
            currentVersion: AppVersionInfo(shortVersion: "2.14.1", build: "28"),
            currentSystemVersion: SystemVersion(major: 15, minor: 2),
            manifestURL: URL(string: "https://updates.example.test/manifest.json"),
            session: session
        )

        let state = await service.checkForUpdates()
        guard case .incompatibleSystem(let info, let required) = state else {
            return XCTFail("Expected incompatibleSystem state, got \(state)")
        }
        XCTAssertEqual(info.version, "3.0.0")
        XCTAssertEqual(required, "16.0")
    }

    func testCurrentVersionReportsUpToDateForStableAndPrereleaseManifest() async throws {
        let data = Data(#"{"version":"2.5.0-beta"}"#.utf8)
        let session = StubUpdateSession(
            result: .success((data, response(url: "https://updates.example.test/manifest.json")))
        )
        let service = UpdateService(
            currentVersion: AppVersionInfo(shortVersion: "2.5.0", build: "4"),
            manifestURL: URL(string: "https://updates.example.test/manifest.json"),
            session: session
        )

        let state = await service.checkForUpdates()

        XCTAssertEqual(state, .upToDate)
    }

    func testHTTPStatusInvalidJSONAndOversizedPayloadBecomeFailedStates() async throws {
        let statusSession = StubUpdateSession(
            result: .success((Data(), response(url: "https://updates.example.test/manifest.json", status: 503)))
        )
        let statusService = UpdateService(
            currentVersion: AppVersionInfo(shortVersion: "2.5.0", build: "4"),
            manifestURL: URL(string: "https://updates.example.test/manifest.json"),
            session: statusSession
        )
        let statusState = await statusService.checkForUpdates()
        XCTAssertEqual(statusState, .failed("更新服务器返回 HTTP 503"))

        let invalidSession = StubUpdateSession(
            result: .success((Data(#"{"version":2.5}"#.utf8), response(url: "https://updates.example.test/manifest.json")))
        )
        let invalidService = UpdateService(
            currentVersion: AppVersionInfo(shortVersion: "2.5.0", build: "4"),
            manifestURL: URL(string: "https://updates.example.test/manifest.json"),
            session: invalidSession
        )
        let invalidState = await invalidService.checkForUpdates()
        XCTAssertEqual(invalidState, .failed("更新清单格式无效"))

        let oversizedData = Data(repeating: 0x20, count: UpdateService.maximumManifestBytes + 1)
        let oversizedSession = StubUpdateSession(
            result: .success((oversizedData, response(url: "https://updates.example.test/manifest.json")))
        )
        let oversizedService = UpdateService(
            currentVersion: AppVersionInfo(shortVersion: "2.5.0", build: "4"),
            manifestURL: URL(string: "https://updates.example.test/manifest.json"),
            session: oversizedSession
        )
        let oversizedState = await oversizedService.checkForUpdates()
        XCTAssertEqual(oversizedState, .failed("更新清单体积超出限制"))
    }

    func testUntrustedResponseHostIsRejected() async throws {
        let data = Data(#"{"version":"2.6.0"}"#.utf8)
        let session = StubUpdateSession(
            result: .success((data, response(url: "https://evil.attacker.example/manifest.json")))
        )
        let service = UpdateService(
            currentVersion: AppVersionInfo(shortVersion: "2.5.0", build: "4"),
            manifestURL: URL(string: "https://updates.example.test/manifest.json"),
            session: session
        )

        let state = await service.checkForUpdates()
        XCTAssertEqual(state, .failed("更新源地址无效"))
    }

    func testRedirectDelegateEnforcesHTTPSAndTrustedHosts() {
        let allowed = UpdateManifestConfiguration.trustedHosts(
            for: URL(string: "https://updates.example.test/manifest.json")
        )
        let delegate = HTTPSOnlyRedirectDelegate(allowedHosts: allowed)
        let dummySession = URLSession(configuration: .ephemeral)
        defer { dummySession.invalidateAndCancel() }
        let task = dummySession.dataTask(with: URL(string: "https://updates.example.test/manifest.json")!)
        let redirectResponse = response(url: "https://updates.example.test/manifest.json", status: 302)

        func evaluateRedirect(_ urlString: String) -> URLRequest? {
            var captured: URLRequest?
            let exp = expectation(description: "redirect \(urlString)")
            delegate.urlSession(
                dummySession,
                task: task,
                willPerformHTTPRedirection: redirectResponse,
                newRequest: URLRequest(url: URL(string: urlString)!)
            ) { result in
                captured = result
                exp.fulfill()
            }
            wait(for: [exp], timeout: 1)
            return captured
        }

        XCTAssertNotNil(evaluateRedirect("https://github.com/easonwong2026-del/AICC/releases"))
        XCTAssertNotNil(evaluateRedirect("https://updates.example.test/v2.json"))
        XCTAssertNil(evaluateRedirect("http://github.com/easonwong2026-del/AICC/releases"))
        XCTAssertNil(evaluateRedirect("https://untrusted.example.net/manifest.json"))
    }

    func testTimeoutIsReportedAndNoRetryIsStarted() async {
        let session = StubUpdateSession(result: .failure(URLError(.timedOut)))
        let service = UpdateService(
            currentVersion: AppVersionInfo(shortVersion: "2.5.0", build: "4"),
            manifestURL: URL(string: "https://updates.example.test/manifest.json"),
            session: session
        )

        let state = await service.checkForUpdates()
        XCTAssertEqual(state, .failed("检查更新超时，请稍后重试"))
        XCTAssertEqual(session.requests.count, 1)
    }

    func testBackgroundCheckThrottlesAndRespectsIgnoreVersion() async throws {
        let suiteName = "com.aieink.dashboard.tests.update.\(UUID().uuidString)"
        let defaults = UserDefaults(suiteName: suiteName)!
        defer { defaults.removePersistentDomain(forName: suiteName) }

        var clock = Date(timeIntervalSince1970: 1_700_000_000)
        let data = Data(#"{"version":"2.6.0","build":"30"}"#.utf8)
        let session = StubUpdateSession(
            result: .success((data, response(url: "https://updates.example.test/manifest.json")))
        )
        let service = UpdateService(
            currentVersion: AppVersionInfo(shortVersion: "2.5.0", build: "4"),
            currentSystemVersion: SystemVersion(major: 15, minor: 0),
            manifestURL: URL(string: "https://updates.example.test/manifest.json"),
            session: session,
            userDefaults: defaults,
            autoCheckInterval: 3600,
            now: { clock }
        )

        // Disabled auto-check does not fire network call.
        _ = await service.checkForUpdatesIfDue(autoCheckEnabled: false)
        XCTAssertEqual(session.requests.count, 0)

        // First due check runs and finds 2.6.0.
        _ = await service.checkForUpdatesIfDue(autoCheckEnabled: true)
        XCTAssertEqual(session.requests.count, 1)
        XCTAssertEqual(service.visibleUpdate?.version, "2.6.0")

        // Second check within interval is throttled.
        clock = clock.addingTimeInterval(600)
        _ = await service.checkForUpdatesIfDue(autoCheckEnabled: true)
        XCTAssertEqual(session.requests.count, 1)

        // Ignoring hides visibleUpdate while keeping availableUpdate.
        let update = try XCTUnwrap(service.availableUpdate)
        service.ignoreUpdate(update)
        XCTAssertNil(service.visibleUpdate)
        XCTAssertEqual(service.availableUpdate?.version, "2.6.0")

        // Manual check clears ignored version so the user sees the update again.
        _ = await service.checkForUpdates(manual: true)
        XCTAssertEqual(session.requests.count, 2)
        XCTAssertEqual(service.visibleUpdate?.version, "2.6.0")
    }

    func testCheckingDoesNotStartASecondConcurrentRequest() async {
        let session = BlockingUpdateSession()
        let service = UpdateService(
            currentVersion: AppVersionInfo(shortVersion: "2.5.0", build: "4"),
            manifestURL: URL(string: "https://updates.example.test/manifest.json"),
            session: session
        )

        let firstCheck = Task { await service.checkForUpdates() }
        while session.requestCount == 0 {
            await Task.yield()
        }

        XCTAssertEqual(service.state, .checking)
        let duplicateState = await service.checkForUpdates()
        XCTAssertEqual(duplicateState, .checking)
        XCTAssertEqual(session.requestCount, 1)

        session.finish(
            data: Data(#"{"version":"2.5.0"}"#.utf8),
            response: response(url: "https://updates.example.test/manifest.json")
        )
        let firstState = await firstCheck.value
        XCTAssertEqual(firstState, .upToDate)
    }

    func testOwnedSessionDeallocatesWithUpdateService() {
        weak var weakService: UpdateService?
        autoreleasepool {
            let service = UpdateService(
                currentVersion: AppVersionInfo(shortVersion: "2.5.0", build: "4"),
                manifestURL: URL(string: "https://updates.example.test/manifest.json")
            )
            weakService = service
            XCTAssertNotNil(weakService)
        }
        XCTAssertNil(weakService)
    }

    func testRepositoryUpdateManifestDecodesCleanly() throws {
        let testFile = URL(fileURLWithPath: #filePath)
        let repoRoot = testFile
            .deletingLastPathComponent() // Tests
            .deletingLastPathComponent() // MenuBarApp
            .deletingLastPathComponent() // macos
            .deletingLastPathComponent() // repo root
        let manifestURL = repoRoot.appendingPathComponent("updates/aicc-update.json")
        let data = try Data(contentsOf: manifestURL)
        let info = try JSONDecoder().decode(UpdateInfo.self, from: data)
        XCTAssertNotNil(SemanticVersion(info.version))
        if let minSys = info.minimumSystemVersion {
            XCTAssertNotNil(SystemVersion(minSys))
        }
        XCTAssertNotNil(info.downloadURL)
        XCTAssertNotNil(info.releaseNotesURL)
    }

    private func response(url: String, status: Int = 200) -> HTTPURLResponse {
        HTTPURLResponse(
            url: URL(string: url)!,
            statusCode: status,
            httpVersion: "HTTP/1.1",
            headerFields: ["Content-Type": "application/json"]
        )!
    }

    private func makeDownloadService(
        byteLimit: Int = UpdateService.maximumDownloadBytes,
        reveal: @escaping @MainActor (URL) -> Void
    ) -> UpdateService {
        UpdateService(
            manifestURL: URL(string: "https://updates.example.test/manifest.json"),
            downloadSession: StubDownloadProtocol.makeSession(),
            downloadByteLimit: byteLimit,
            revealDownloadInFinder: reveal
        )
    }

    private func temporaryDownload(named fileName: String) -> URL? {
        let manager = FileManager.default
        let entries = try? manager.contentsOfDirectory(
            at: manager.temporaryDirectory, includingPropertiesForKeys: nil
        )
        return entries?.lazy.filter { $0.lastPathComponent.hasPrefix("AICC-update-") }
            .map { $0.appendingPathComponent(fileName) }
            .first { manager.fileExists(atPath: $0.path) }
    }
}
