#!/bin/bash
exec "$(dirname "$0")/../lib/guest.sh" system/front-app.py "$@"
