cask "supremecommander" do
  version "0.2.1"
  sha256 "95bac8181fa45cd2a152b173c3059a05edb50a0651a29093984e027ba6031d59"

  url "https://github.com/Resplendent-Data/supreme-commander/releases/download/v#{version}/SupremeCommander.dmg"
  name "SupremeCommander"
  desc "Keyboard launcher, calculator and clipboard history"
  homepage "https://github.com/Resplendent-Data/supreme-commander"

  auto_updates true
  depends_on macos: :sonoma

  app "SupremeCommander.app"
end
