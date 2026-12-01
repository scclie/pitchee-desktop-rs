{
  description = "Pitchee Desktop GPUI development environment";

  inputs.nixpkgs.url = "https://github.com/NixOS/nixpkgs/archive/e713fda5ec9fad59317d86214b1ee646a11896ea.tar.gz";

  outputs = { nixpkgs, ... }:
    let
      system = "x86_64-linux";
      pkgs = import nixpkgs { inherit system; };
      core = pkgs.callPackage ./nix/core.nix { };
      # GPUI 0.2.2 needs these for font-kit, xkbcommon, Wayland and Blade's Vulkan backend.
      libraries = with pkgs; [
        fontconfig
        freetype
        libxkbcommon
        wayland
        libxcb
        vulkan-loader
      ];
    in {
      packages.${system}.core = core;
      devShells.${system}.default = pkgs.mkShell {
        nativeBuildInputs = with pkgs; [ cargo rustc rustfmt clippy pkg-config ];
        buildInputs = libraries;
        PITCHEE_CORE_LIBRARY = "${core}/lib/libpitchee_core.so";
        PITCHEE_CORE_INCLUDE_DIR = "${core}/include";
        PITCHEE_MODELS_DIR = "${core}/share/pitchee/models";
        LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath libraries + ":/run/opengl-driver/lib";
        shellHook = ''
          export CARGO_TARGET_DIR="''${CARGO_TARGET_DIR:-''${XDG_CACHE_HOME:-$HOME/.cache}/pitchee-desktop/target}"
        '';
      };
    };
}
