{
  description = "Mutiny: pure Rust and GTK4 desktop terminal with pane mobility and consent-gated MCP";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  };

  outputs = { self, nixpkgs }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "x86_64-darwin"
        "aarch64-darwin"
      ];
      forAllSystems = nixpkgs.lib.genAttrs systems;
    in
    {
      packages = forAllSystems (system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
          cargoToml = builtins.fromTOML (builtins.readFile ./Cargo.toml);
        in
        {
          default = pkgs.rustPlatform.buildRustPackage {
            pname = cargoToml.package.name;
            version = cargoToml.package.version;
            src = ./.;
            cargoLock.lockFile = ./Cargo.lock;

            nativeBuildInputs = [
              pkgs.pkg-config
              pkgs.wrapGAppsHook4
            ];

            buildInputs = [
              pkgs.gtk4
              pkgs.glib
              pkgs.glib-networking
              pkgs.pango
              pkgs.cairo
              pkgs.gdk-pixbuf
              pkgs.harfbuzz
              pkgs.graphene
            ];

            # Wrap GSettings/GIO modules while recording clean host env markers
            # so BundledEnvScrubber keeps child PTY shells free of store paths.
            preFixup = ''
              gappsWrapperArgs+=(
                --run 'for v in LD_LIBRARY_PATH DYLD_LIBRARY_PATH GDK_PIXBUF_MODULE_FILE GIO_EXTRA_MODULES GSETTINGS_SCHEMA_DIR XDG_DATA_DIRS; do if [ -n "''${!v+x}" ]; then export "MUTINY_HOST_SET_$v=1" "MUTINY_HOST_VAL_$v=''${!v}"; else export "MUTINY_HOST_UNSET_$v=1"; fi; done'
              )
            '';

            postInstall = ''
              mkdir -p "$out/share"
              "$out/bin/mutiny" install-desktop \
                --data-dir "$out/share" \
                --exec "$out/bin/mutiny"
            '';

            doCheck = false;

            meta = with pkgs.lib; {
              description = cargoToml.package.description;
              homepage = "https://github.com/GlassHaven/Mutiny";
              license = licenses.agpl3Plus;
              mainProgram = "mutiny";
              platforms = platforms.unix;
            };
          };
        });

      devShells = forAllSystems (system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
        in
        {
          default = pkgs.mkShell {
            inputsFrom = [ self.packages.${system}.default ];
            packages = [
              pkgs.rustc
              pkgs.cargo
              pkgs.clippy
              pkgs.rustfmt
              pkgs.tmux
              pkgs.fish
            ];
          };
        });
    };
}
