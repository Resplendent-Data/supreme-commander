cask "supremecommander" do
  version "0.2.0"
  sha256 "19867c101badd1caf9e07ff197dfdb96855d0fd60655af276a7215bc1d240a28"

  url "https://github.com/Resplendent-Data/supreme-commander/releases/download/v#{version}/SupremeCommander.dmg"
  name "SupremeCommander"
  desc "Keyboard launcher, calculator and clipboard history"
  homepage "https://github.com/Resplendent-Data/supreme-commander"

  auto_updates true
  depends_on macos: :sonoma

  app "SupremeCommander.app"
end
