import XCTest

final class JWVDSmokeTests: XCTestCase {
    private let app = XCUIApplication()
    override func setUpWithError() throws {
        continueAfterFailure = false
        app.launchArguments += ["-AppleLanguages", "(fr)", "-AppleLocale", "fr_FR"]
        app.launch()
        XCTAssertTrue(app.navigationBars["JW Video Downloader"].waitForExistence(timeout: 20))
    }
    private func reveal(_ element: XCUIElement) {
        for _ in 0..<12 {
            if element.exists && element.isHittable { return }
            app.swipeUp()
        }
        XCTAssertTrue(element.isHittable, "Élément introuvable : \(element)")
    }
    func testInitialSettingsAndEmptySelection() throws {
        let language = app.descendants(matching: .any)["Langue"].firstMatch
        XCTAssertTrue(language.exists)
        let toggle = app.switches["jwvd.audioDescriptions"].firstMatch
        reveal(toggle)
        let list = app.collectionViews.firstMatch
        XCTAssertTrue(list.exists)
        // The switch row can be reported hittable while clipped by the list.
        let start = list.coordinate(withNormalizedOffset: CGVector(dx:0.5,dy:0.72))
        let end = list.coordinate(withNormalizedOffset: CGVector(dx:0.5,dy:0.42))
        start.press(forDuration:0.1,thenDragTo:end)
        XCTAssertTrue(toggle.isHittable)
        XCTAssertTrue(toggle.isEnabled)
        let before = XCTAttachment(string: app.debugDescription)
        before.name = "Accessibility before switch tap"; before.lifetime = .keepAlways; add(before)
        let screenshot = XCTAttachment(screenshot: app.screenshot())
        screenshot.name = "Switch centered before tap"; screenshot.lifetime = .keepAlways; add(screenshot)
        let initial = String(describing: toggle.value ?? "")
        toggle.coordinate(withNormalizedOffset: CGVector(dx:0.85,dy:0.5)).tap()
        let changed = XCTNSPredicateExpectation(predicate:NSPredicate(format:"value != %@",initial),object:toggle)
        XCTAssertEqual(XCTWaiter.wait(for:[changed],timeout:5),.completed)
        toggle.coordinate(withNormalizedOffset: CGVector(dx:0.85,dy:0.5)).tap()
        let restored = XCTNSPredicateExpectation(predicate:NSPredicate(format:"value == %@",initial),object:toggle)
        XCTAssertEqual(XCTWaiter.wait(for:[restored],timeout:5),.completed)
        let selected = app.staticTexts["0 vidéo(s) sélectionnée(s)"]
        reveal(selected)
        let download = app.buttons["Télécharger la sélection"]
        for _ in 0..<8 {
            if download.exists { break }
            let from = list.coordinate(withNormalizedOffset:CGVector(dx:0.5,dy:0.76))
            let to = list.coordinate(withNormalizedOffset:CGVector(dx:0.5,dy:0.48))
            from.press(forDuration:0.1,thenDragTo:to)
        }
        XCTAssertTrue(download.waitForExistence(timeout:10))
        XCTAssertFalse(download.isEnabled)
        let subtitles = app.buttons["Sous-titres de la sélection"]
        // SwiftUI List lazily creates off-screen rows; materialize without tapping a disabled control.
        for _ in 0..<8 {
            if subtitles.exists { break }
            let from = list.coordinate(withNormalizedOffset:CGVector(dx:0.5,dy:0.76))
            let to = list.coordinate(withNormalizedOffset:CGVector(dx:0.5,dy:0.48))
            from.press(forDuration:0.1,thenDragTo:to)
        }
        XCTAssertTrue(subtitles.waitForExistence(timeout:10))
        XCTAssertFalse(subtitles.isEnabled)
    }
    func testRejectsUntrustedFinderWithoutMediaTransfer() throws {
        let field = app.textFields["jwvd.finderInput"]
        reveal(field)
        field.tap()
        field.typeText("https://example.invalid/finder?lank=test")
        XCTAssertEqual(field.value as? String,"https://example.invalid/finder?lank=test")
        field.typeText("\n")
        let button = app.buttons["jwvd.openFinder"]
        reveal(button)
        button.tap()
        let error = app.staticTexts["jwvd.status"]
        for _ in 0..<10 {
            if error.exists { break }
            app.swipeUp()
        }
        XCTAssertTrue(error.waitForExistence(timeout: 15))
        let rejected = XCTNSPredicateExpectation(predicate:NSPredicate(format:"label == %@","Lien vidéo JW.org requis"),object:error)
        XCTAssertEqual(XCTWaiter.wait(for:[rejected],timeout:15),.completed)
    }
    func testLoadsRealFrenchLanguageCatalogueMetadataOnly() throws {
        let button = app.buttons["Actualiser les langues"]
        reveal(button)
        button.tap()
        let status = app.staticTexts.containing(NSPredicate(format: "label MATCHES %@", "^[0-9]+ langues$")).firstMatch
        for _ in 0..<10 {
            if status.exists { break }
            app.swipeUp()
        }
        XCTAssertTrue(status.waitForExistence(timeout: 45))
        let count = Int(status.label.split(separator: " ").first ?? "") ?? 0
        XCTAssertGreaterThan(count, 100)
    }
}
