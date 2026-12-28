# Outils qui compilent le Betaflight livré avec le jeu, à une version figée de nixpkgs.
{ pkgs ? import (fetchTarball {
    url = "https://github.com/NixOS/nixpkgs/archive/458eea23fac6699754aa45b16e705cbb3ce75ef3.tar.gz";
    sha256 = "sha256-YUuczPj9zHlTbte2pekR56cN5hZ5B9ykGG3jCao9bEo=";
  }) { } }:
pkgs.mkShell {
  packages = with pkgs; [ gnumake openssl perl python3 ];
  # glibc liée dans le programme : il démarre alors sur tout Linux x86-64. Elle est en LGPL : ses
  # sources et les correctifs de nixpkgs accompagnent l'archive.
  NIX_LDFLAGS = "-L${pkgs.glibc.static}/lib";
  GLIBC_SOURCES = [ pkgs.glibc.src ] ++ pkgs.glibc.patches;
}
