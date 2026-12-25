import Foundation
import FoundationModels
import Translation

struct AvailabilityReply: Encodable {
    /// `available`, or why the on-device model cannot be used.
    let model: String
    let images: Bool
    let translation: Languages

    struct Languages: Encodable {
        /// Languages that translate to the user's own language without a download.
        let installed: [String]
        let supported: [String]
    }
}

func availability() async -> AvailabilityReply {
    let model = SystemLanguageModel.default
    let checker = LanguageAvailability()
    var installed: [String] = []
    var supported: [String] = []
    for language in await checker.supportedLanguages {
        supported.append(language.minimalIdentifier)
        if await checker.status(from: language, to: nil) == .installed {
            installed.append(language.minimalIdentifier)
        }
    }
    return AvailabilityReply(
        model: model.unavailableReason ?? "available",
        images: model.isAvailable && model.capabilities.contains(.vision),
        translation: .init(installed: installed.sorted(), supported: supported.sorted()))
}

extension SystemLanguageModel {
    var unavailableReason: String? {
        switch availability {
        case .available: nil
        case .unavailable(.deviceNotEligible): "This Mac does not support Apple Intelligence."
        case .unavailable(.appleIntelligenceNotEnabled): "Apple Intelligence is turned off in System Settings."
        case .unavailable(.modelNotReady): "The Apple Intelligence model is still downloading."
        case .unavailable: "Apple Intelligence is not available."
        }
    }
}
