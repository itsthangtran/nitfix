import Foundation
import ServiceManagement

@_cdecl("nitfix_login_status")
func loginStatus() -> Int32 {
    switch SMAppService.mainApp.status {
    case .enabled: 1
    case .requiresApproval: 2
    default: 0
    }
}

/// Answers with an error text that the caller frees, or null.
@_cdecl("nitfix_login_set")
func setLogin(_ on: Bool) -> UnsafeMutablePointer<CChar>? {
    do {
        try on ? SMAppService.mainApp.register() : SMAppService.mainApp.unregister()
        return nil
    } catch {
        // macOS also throws when the item only waits for approval, or was gone already.
        let status = SMAppService.mainApp.status
        if status == (on ? .requiresApproval : .notRegistered) { return nil }
        return strdup(error.localizedDescription)
    }
}

@_cdecl("nitfix_login_settings")
func openLoginSettings() {
    SMAppService.openSystemSettingsLoginItems()
}
