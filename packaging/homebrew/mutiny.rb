class Mutiny < Formula
  desc "Pure Rust and GTK4 desktop terminal with pane mobility and consent-gated MCP"
  homepage "https://github.com/GlassHaven/Mutiny"
  url "https://github.com/GlassHaven/Mutiny/archive/refs/tags/v1.0.0.tar.gz"
  license "AGPL-3.0-or-later"
  head "https://github.com/GlassHaven/Mutiny.git", branch: "main"

  depends_on "pkgconf" => :build
  depends_on "rust" => :build
  depends_on "glib-networking"
  depends_on "gtk4"

  def install
    system "cargo", "install", *std_cargo_args
    system bin/"mutiny", "install-desktop", "--data-dir", share, "--exec", opt_bin/"mutiny"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/mutiny --version")
  end
end
