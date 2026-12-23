cask "llm-guard-inspector" do
  version "0.10.0"
  sha256 "831028f1a2ec677196c5c8ace3d639dc647b9df8ba541e2e936c2706e9d1e5b5"

  url "https://github.com/HendrikReh/llm-guard/releases/download/v#{version}/LLM-Guard-Inspector-v#{version}-macos-arm64.zip"
  name "LLM-Guard Inspector"
  desc "Inspect prompts for injection attempts and compare scan results"
  homepage "https://github.com/HendrikReh/llm-guard"

  depends_on arch: :arm64
  depends_on :macos

  app "LLM-Guard Inspector.app"

  zap trash: "~/Library/Application Support/llm-guard/theme"
end
