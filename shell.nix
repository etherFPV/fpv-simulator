# Outils de développement du projet : nix-shell (rien n'est installé dans le système).
# Rust vient de rustup (toolchain stable), pas de Nix.
{ pkgs ? import <nixpkgs> { } }:
pkgs.mkShell {
  packages = with pkgs; [
    clang-tools # clangd, pour le plugin C++
    cargo-deny # contrôle des licences
    cargo-about # licences des bibliothèques livrées
    cargo-zigbuild # bibliothèque livrée, pour des Linux plus anciens
    zig
    cargo-nextest # tests
    rust-cbindgen # en-tête C de drone-ffi
    gcc
    gnumake # compilation de Betaflight SITL
    imagemagick # clarté des images des essais
    openssl # signature des extensions
    meshoptimizer # gltfpack, allège les modèles 3D
  ];
}
