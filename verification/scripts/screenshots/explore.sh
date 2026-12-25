. /tmp/nitfix/scripts/media/lib.sh
drive key 20 cmd shift; sleep 1.5; shot thumb; axdump screencaptureui 6
nitfixctl enable screenshot-auto-preview; sleep 3; shot opened; axdump screencaptureui 9
defaults read com.apple.screencapture; ls -l@ ~/Desktop; log show --last 1m --predicate 'process == "nitfix"' --style compact | tail -30
