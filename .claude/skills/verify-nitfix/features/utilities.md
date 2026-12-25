# Utilities

Run `verification/scripts/input/verify.sh b utilities [slug...]`.

- Locks end after six presses of Command less than two seconds apart, at their time limit, when Secure Keyboard Entry starts, and with the app. An open password prompt in the guest makes them refuse to start.
- `default-browser` presses the button of the system prompt, owned by `CoreServicesUIAgent`. Without Accessibility the prompt stays for the user. The test browser lives in `~/Applications`, because apps in `/tmp` are not offered.
- `keep-awake` shows in `pmset -g assertions`.
- Trackpad gestures during a lock need hardware.
