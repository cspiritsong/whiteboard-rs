#!/usr/bin/env bash
# Wrapper: runs the CD bridge test binary and keeps only its JSON-RPC lines (libtest prints its own lines on stdout).
# Usage: cd-server.sh <test-binary> <package-folder>    The folder name of the package is the plugin name. HERMES_HOME comes from the caller (the oracle).
set -u
BIN=${1:?test binary}; PKG=${2:?package folder}
S5_CD_PACKAGE=$PKG "$BIN" plugins::s5_cd::s5_cd_bridge --exact --nocapture --test-threads=1 | grep --line-buffered '^{"jsonrpc"'
