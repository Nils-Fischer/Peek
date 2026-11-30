cask "peek" do
  version "0.1.0"
  sha256 "0000000000000000000000000000000000000000000000000000000000000000"

  url "https://github.com/Nils-Fischer/Peek/releases/download/v#{version}/Peek-#{version}.zip"
  name "Peek"
  desc "Quick Look previews for Jupyter notebooks, Markdown and source code"
  homepage "https://github.com/Nils-Fischer/Peek"

  livecheck do
    url :url
    strategy :github_latest
  end

  depends_on macos: :sequoia

  app "Peek.app"

  zap trash: [
    "~/Library/Application Scripts/com.nilsfischer.peek*",
    "~/Library/Caches/com.nilsfischer.peek",
    "~/Library/Containers/com.nilsfischer.peek*",
    "~/Library/HTTPStorages/com.nilsfischer.peek",
    "~/Library/Preferences/com.nilsfischer.peek.plist",
    "~/Library/Saved Application State/com.nilsfischer.peek.savedState",
  ]

  caveats <<~EOS
    Open Peek once to turn on the previews:
      open -a Peek
  EOS
end
