#!/bin/bash
nitfixctl ping
nitfixctl list | wc -l
date > "$OUT/lease.txt"
