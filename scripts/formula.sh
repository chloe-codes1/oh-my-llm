#!/bin/bash
# Prints the Homebrew formula for a release: formula.sh VERSION FOLDER-WITH-ARCHIVES
set -euo pipefail
version=$1 folder=$2
base=https://github.com/chloe-codes1/oh-my-llm/releases/download/v$version
for target in {aarch64,x86_64}-{apple-darwin,unknown-linux-gnu}; do
  file=$folder/oml-$target.tar.gz
  [ -s "$file" ] || { echo "$file is missing or empty" >&2; exit 1; }
  sum=$(shasum -a 256 "$file")
  printf -v "sum_${target//-/_}" %s "${sum%% *}"
done
entry() {
  local name=sum_${1//-/_}
  printf '      url "%s"\n      sha256 "%s"\n' "$base/oml-$1.tar.gz" "${!name}"
}
cat <<RUBY
class Oml < Formula
  desc "Use your Mac as a private LLM server for Claude Code and Codex"
  homepage "https://github.com/chloe-codes1/oh-my-llm"
  version "$version"
  license "MIT"

  on_macos do
    on_arm do
$(entry aarch64-apple-darwin)
    end
    on_intel do
$(entry x86_64-apple-darwin)
    end
  end

  on_linux do
    on_arm do
$(entry aarch64-unknown-linux-gnu)
    end
    on_intel do
$(entry x86_64-unknown-linux-gnu)
    end
  end

  def install
    bin.install "oml"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/oml --version")
  end
end
RUBY
