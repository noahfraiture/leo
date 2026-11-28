{
  inputs = {
    nixpkgs.url = "github:nixos/nixpkgs?ref=nixos-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    { nixpkgs, ... }@inputs:
    let
      systems = [ "x86_64-linux" "aarch64-linux" "aarch64-darwin" ];
      forEachSystem = nixpkgs.lib.genAttrs systems;
    in
    {
      devShells = forEachSystem (system:
        let
          pkgs = import nixpkgs {
            inherit system;
            config.allowUnfree = true;
            overlays = [
              inputs.rust-overlay.overlays.default
              (final: prev: {
                rustToolchain = prev.rust-bin.stable.latest.default.override {
                  extensions = [ "rust-src" "llvm-tools-preview" ];
                  targets = [ "wasm32-unknown-unknown" ];
                };
              })
            ];
          };
          linuxRuntime = pkgs.lib.optionalAttrs pkgs.stdenv.isLinux {
            # The NixOS development shell can launch the upstream ELF directly.
            NIX_LD = pkgs.stdenv.cc.bintools.dynamicLinker;
            NIX_LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath [
              pkgs.stdenv.cc.cc.lib
              pkgs.openssl
              pkgs.vulkan-loader
            ];
          };
        in
        {
          default = pkgs.mkShell (linuxRuntime // {
            packages = with pkgs; [
              (if stdenv.isDarwin then vlc-bin else vlc)
              just
              mediamtx
              ffmpeg
              python3
              tailwindcss_4
              dioxus-cli
              bacon
              cargo-llvm-cov
              rustToolchain
            ] ++ lib.optionals stdenv.isLinux [
              pkg-config
              gtk3
              webkitgtk_4_1
              xdotool
              patchelf
            ];

            DIRENV = "Leo";
          });
        });
    };
}
