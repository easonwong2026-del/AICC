import Foundation
import XCTest
@testable import AICCCore

final class BridgeBinaryTests: XCTestCase {
    private let bundle = URL(fileURLWithPath: "/checkout/dist/mac/AICC.app", isDirectory: true)
    private let workingDirectory = URL(fileURLWithPath: "/checkout/macos", isDirectory: true)
    private let bundled = "/checkout/dist/mac/AICC.app/Contents/Helpers/aicc-bridge"
    private let release = "/checkout/bridge/target/release/aicc-bridge"
    private let debug = "/checkout/bridge/target/debug/aicc-bridge"

    private func locate(_ env: [String: String], _ paths: String...) -> String? {
        BridgeBinary.locate(bundleURL: bundle, environment: env, workingDirectory: workingDirectory) {
            paths.contains($0)
        }?.path
    }

    func testProductionUsesBundledExecutableOnly() {
        XCTAssertEqual(locate([:], bundled, release), bundled)
        XCTAssertNil(locate(["AICC_BRIDGE_PATH": "/tmp/override", "AICC_DEV": "0"], release, debug, "/tmp/override"))
    }

    func testDevelopmentOverrideMayReplaceBundledExecutable() {
        XCTAssertEqual(locate(["AICC_DEV": "1", "AICC_BRIDGE_PATH": "/tmp/override"], bundled, "/tmp/override"), "/tmp/override")
        XCTAssertEqual(locate(["AICC_DEV": "1", "AICC_BRIDGE_PATH": "/tmp/missing"], bundled), bundled)
    }

    func testDevelopmentUsesCheckoutReleaseThenDebug() {
        XCTAssertEqual(locate(["AICC_DEV": "1"], debug, release), release)
        XCTAssertEqual(locate(["AICC_DEV": "1"], debug), debug)
        XCTAssertNil(locate(["AICC_DEV": "1"]))
    }
}
