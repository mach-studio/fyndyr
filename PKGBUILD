# Maintainer: Kenny West <mach.studio.dev at gmail dot com>
# Contributor: Kenny West <mach.studio.dev at gmail dot com>
pkgname=fyndyr-git
_pkgname=fyndyr
pkgver=0.1.0.r0.g0000000
pkgrel=1
pkgdesc="A file manager in the style of the macOS Finder, with SFTP"
arch=('x86_64')
url="https://github.com/mach-studio/fyndyr"
# MIT for Fyndyr and Symbols Nerd Font; OFL-1.1 for the bundled Inter font
license=('MIT' 'OFL-1.1')
# Linked: glibc libgcc openssl libssh2 sqlite.
# Loaded at run time with dlopen by winit/wgpu, so namcap can't see them:
# wayland libxkbcommon libxkbcommon-x11 libx11 libxcursor libxi libxrandr vulkan-icd-loader.
# xdg-utils: double-clicking a file runs xdg-open (the `open` crate).
# fontconfig: its config is read to find system fonts (fontdb).
# Network discovery reads /proc/net/arp itself, so net-tools isn't needed.
depends=(
  'glibc' 'libgcc'
  'openssl' 'libssh2' 'sqlite'
  'wayland' 'libxkbcommon' 'libxkbcommon-x11' 'libx11' 'libxcursor' 'libxi' 'libxrandr'
  'vulkan-icd-loader'
  'fontconfig'
  'hicolor-icon-theme'
  'xdg-utils'
)
makedepends=('cargo' 'git' 'pkgconf')
# unzip: archive tests. desktop-file-utils: desktop-file-validate in check().
# The pacman hook that refreshes .desktop files ships with desktop-file-utils,
# so it is not a runtime dependency.
checkdepends=('unzip' 'desktop-file-utils')
optdepends=(
  'openssh: ssh-agent and key management'
  'vulkan-driver: hardware-accelerated rendering'
  'udisks2: mount, unmount and eject volumes without a password'
  'polkit: administrator password for First Aid and Erase'
  'exfatprogs: erase volumes as ExFAT'
  'dosfstools: erase volumes as MS-DOS (FAT32)'
  'ntfs-3g: erase volumes as NTFS'
  'noto-fonts-cjk: show Chinese, Japanese and Korean names'
)
# The release binary keeps no debug symbols, so a -debug package would be empty
options=('!debug')
provides=("$_pkgname")
conflicts=("$_pkgname")
source=("$_pkgname::git+$url.git")
sha256sums=('SKIP')

pkgver() {
  cd "$_pkgname"
  if git describe --tags >/dev/null 2>&1; then
    # v0.2.0-12-gabc1234 -> 0.2.0.r12.gabc1234
    git describe --long --tags --abbrev=7 | sed 's/^v//;s/\([^-]*-g\)/r\1/;s/-/./g'
  else
    printf "0.1.0.r%s.g%s" "$(git rev-list --count HEAD)" "$(git rev-parse --short=7 HEAD)"
  fi
}

prepare() {
  cd "$_pkgname"
  export RUSTUP_TOOLCHAIN=stable
  # Needs Cargo.lock committed to the repo (it also pins the iced commit)
  cargo fetch --locked --target "$(rustc -vV | sed -n 's/host: //p')"
}

build() {
  cd "$_pkgname"
  export RUSTUP_TOOLCHAIN=stable
  export CARGO_TARGET_DIR=target
  # Link the system libssh2 instead of building the bundled copy
  export LIBSSH2_SYS_USE_PKG_CONFIG=1
  # Shown in the About window; empty when this is not a git checkout
  export FYNDYR_GIT_COMMIT="$(git rev-parse --short=7 HEAD 2>/dev/null || true)"
  cargo build --frozen --release
}

check() {
  cd "$_pkgname"
  export RUSTUP_TOOLCHAIN=stable
  export CARGO_TARGET_DIR=target
  export LIBSSH2_SYS_USE_PKG_CONFIG=1
  # Keep the tests out of the builder's own home: settings, fyndyr.db, the
  # download cache and ~/.ssh all resolve under $srcdir instead. Cargo (and
  # rustup) keep using the real ones, where prepare() fetched the crates.
  export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
  export RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
  export HOME="$srcdir/check-home"
  export XDG_CONFIG_HOME="$HOME/.config"
  export XDG_DATA_HOME="$HOME/.local/share"
  export XDG_CACHE_HOME="$HOME/.cache"
  mkdir -p "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_CACHE_HOME"
  # The SFTP tests are #[ignore]d (they need an SSH server); nothing needs a display.
  # --release reuses the build() artifacts instead of compiling everything again.
  desktop-file-validate assets/fyndyr.desktop
  cargo test --frozen --release
}

package() {
  cd "$_pkgname"
  install -Dm755 "target/release/$_pkgname" -t "$pkgdir/usr/bin/"
  install -Dm644 "assets/$_pkgname.desktop" -t "$pkgdir/usr/share/applications/"
  install -Dm644 "assets/icons/$_pkgname.svg" \
    "$pkgdir/usr/share/icons/hicolor/scalable/apps/$_pkgname.svg"
  install -Dm644 LICENSE -t "$pkgdir/usr/share/licenses/$pkgname/"
  install -Dm644 assets/fonts/Inter-OFL.txt -t "$pkgdir/usr/share/licenses/$pkgname/"
  install -Dm644 assets/fonts/SymbolsNerdFont-LICENSE.txt -t "$pkgdir/usr/share/licenses/$pkgname/"
  install -Dm644 README.md -t "$pkgdir/usr/share/doc/$pkgname/"
}
