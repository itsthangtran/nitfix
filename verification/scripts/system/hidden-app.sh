#!/bin/bash
exec "$(dirname "$0")/../lib/guest.sh" system/hidden-app.py "$@"
