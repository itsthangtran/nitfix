import Foundation
import NaturalLanguage
import Translation

struct TranslationReply: Encodable {
    let text: String
    let source: String
    let target: String
}

func translate(_ text: String, to targetCode: String) async throws -> TranslationReply {
    let target = Locale.Language(identifier: targetCode)
    let recognizer = NLLanguageRecognizer()
    recognizer.processString(text)
    guard let detected = recognizer.dominantLanguage, detected != .undetermined else {
        throw Failure("Could not tell what language the text is in.")
    }
    let source = Locale.Language(identifier: detected.rawValue)
    if source.languageCode == target.languageCode, source.script == target.script {
        return TranslationReply(text: text, source: source.minimalIdentifier, target: target.minimalIdentifier)
    }

    switch await LanguageAvailability().status(from: source, to: target) {
    case .installed: break
    case .supported:
        throw Failure(
            "\(name(of: source)) to \(name(of: target)) is not downloaded. Add it in System Settings > General > Language & Region > Translation Languages."
        )
    case .unsupported: throw Failure("macOS cannot translate \(name(of: source)) to \(name(of: target)).")
    @unknown default: throw Failure("macOS cannot translate \(name(of: source)) to \(name(of: target)).")
    }

    let response = try await TranslationSession(installedSource: source, target: target).translate(text)
    return TranslationReply(
        text: response.targetText, source: response.sourceLanguage.minimalIdentifier,
        target: response.targetLanguage.minimalIdentifier)
}

private func name(of language: Locale.Language) -> String {
    Locale.current.localizedString(forIdentifier: language.minimalIdentifier) ?? language.minimalIdentifier
}
