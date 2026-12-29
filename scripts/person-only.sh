#!/bin/bash
# Prints the files of a change that only a person may merge: all but the ones below. A new kind of file,
# such as a build script that cargo runs by itself, then waits for a person too. person-only.sh < FILE-NAMES
set -euo pipefail
grep -vxE \
  -e 'src/(doctor|status|view)\.rs' \
  -e 'tests/.+\.rs' \
  -e 'docs/(configuration|troubleshooting)\.md' || [ $? = 1 ]
