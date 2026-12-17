#!/bin/sh
# Linux: builds the tools when they are not built or are out of date, then runs `sb4` from this
# checkout with what it is given. `sh sb4.sh build` builds everything from extracted/; see README.md.
#
# With no working C compiler (a Steam Deck has none), the tools cannot be built first, so this
# script fetches the one `sb4` itself uses (Zig, from ziglang.org, checked against the pin below)
# into toolchain/ and points cargo at it. It needs no administrator rights.
set -e
cd "$(dirname "$0")"
PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"

ZIG_VERSION=0.15.2
GLIBC=2.17
ZIG_SHA256_X86_64=02aa270f183da276e5b5920b1dac44a63f1a49e55050ebde3aecc9eb82f93239
ZIG_SHA256_AARCH64=958ed7d1e00d0ea76590d27666efbf7a932281b3d7ba0c6b01b0ff26498f667f

# Faceship needs Rust 1.99.1 or newer: older ones have compiler bugs that were fixed in point
# releases. Where there is none, or only an older one of the system's packages (which stays as it
# is), rustup puts Rust in the home folder; one that came with rustup is updated (to the stable
# one, never nightly).
oldest=1.99.1
rust_ok() {
    have=$(cargo --version 2>/dev/null | cut -d' ' -f2 | cut -d- -f1)
    [ -n "$have" ] && [ "$(printf '%s\n%s\n' "$oldest" "$have" | sort -V | head -n 1)" = "$oldest" ]
}

# fetch <address> <file>
fetch() {
    if command -v curl >/dev/null 2>&1; then curl -fL --proto '=https' --proto-redir '=https' --retry 3 -o "$2" "$1"
    elif command -v wget >/dev/null 2>&1; then wget --https-only -O "$2" "$1"
    else echo "Neither curl nor wget is here to download with: run the setup program instead." >&2; return 1; fi
}

sha256_of() {
    if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1
}

install_rust() {
    case "$(uname -s)-$(uname -m)" in
        Linux-x86_64) host=x86_64-unknown-linux-gnu ;;
        Linux-aarch64) host=aarch64-unknown-linux-gnu ;;
        Darwin-arm64) host=aarch64-apple-darwin ;;
        Darwin-x86_64) host=x86_64-apple-darwin ;;
        *) echo "rustup has no installer for this system: install Rust $oldest or newer and run this again." >&2; exit 1 ;;
    esac
    echo "Faceship is built with Rust ($oldest or newer), which rustup (from rust-lang.org) puts in your home folder: about 1 GB, with no password."
    if [ -t 0 ]; then
        printf 'Install it now? [Y/n] '
        read -r answer
        case "$answer" in [Nn]*) echo "Rust is needed: install it from https://rustup.rs and run this again." >&2; exit 1 ;; esac
    fi
    rustup_dir=$(mktemp -d)
    from="https://static.rust-lang.org/rustup/dist/$host/rustup-init"
    fetch "$from" "$rustup_dir/rustup-init" && fetch "$from.sha256" "$rustup_dir/sum" || { rm -rf "$rustup_dir"; echo "Rust's installer could not be downloaded." >&2; exit 1; }
    if [ "$(sha256_of "$rustup_dir/rustup-init")" != "$(cut -c1-64 "$rustup_dir/sum")" ]; then
        rm -rf "$rustup_dir"; echo "The download of Rust's installer does not match its checksum: it was not used." >&2; exit 1
    fi
    chmod 700 "$rustup_dir/rustup-init"
    RUSTUP_INIT_SKIP_PATH_CHECK=yes "$rustup_dir/rustup-init" -y --profile minimal --default-toolchain stable || { rm -rf "$rustup_dir"; exit 1; }
    rm -rf "$rustup_dir"
    hash -r 2>/dev/null || true
}

if ! command -v cargo >/dev/null 2>&1; then
    install_rust
elif ! rust_ok; then
    if command -v rustup >/dev/null 2>&1; then
        echo "Rust is older than $oldest: updating it (rustup update stable)."
        rustup update stable
    else
        install_rust
    fi
fi
rust_ok || { echo "Faceship needs Rust $oldest or newer (the stable one): run 'rustup update stable' and 'rustup default stable', then run this again." >&2; exit 1; }

# Whether the system's `cc` really compiles and links a program that uses the C library's headers.
cc_works() {
    probe=$(mktemp -d) || return 1
    printf '#include <stdio.h>\n#include <math.h>\nint main(int c, char **v) { printf("ok %%f\\n", sqrt((double)c)); return 0; }\n' > "$probe/p.c"
    if cc "$probe/p.c" -o "$probe/p" -lm >/dev/null 2>&1; then rc=0; else rc=1; fi
    rm -rf "$probe"
    return $rc
}

bootstrap_toolchain() {
    arch=$(uname -m)
    case "$arch" in
        x86_64) want=$ZIG_SHA256_X86_64 ;;
        aarch64) want=$ZIG_SHA256_AARCH64 ;;
        *) echo "No C compiler works here, and Faceship has no toolchain for $arch: install one (README.md, \"Building on Linux\")." >&2; exit 1 ;;
    esac
    here=$(pwd)
    tc="$here/toolchain"
    zig="$tc/zig-$ZIG_VERSION/zig"
    mkdir -p "$tc/bin" "$tc/cache"
    if ! "$zig" version >/dev/null 2>&1; then
        file="$tc/zig-$ZIG_VERSION.tar.xz"
        echo "No working C compiler: fetching Zig $ZIG_VERSION (about 54 MB) from ziglang.org into $tc ..."
        fetch "https://ziglang.org/download/$ZIG_VERSION/zig-$arch-linux-$ZIG_VERSION.tar.xz" "$file"
        got=$(sha256_of "$file")
        if [ "$got" != "$want" ]; then rm -f "$file"; echo "The download of Zig has SHA-256 $got, not $want: it was not used." >&2; exit 1; fi
        rm -rf "$tc/zig-$ZIG_VERSION"
        mkdir -p "$tc/zig-$ZIG_VERSION"
        tar -xJf "$file" -C "$tc/zig-$ZIG_VERSION" --strip-components=1
        rm -f "$file"
    fi
    # The tools as scripts: rustc's -lgcc_s is Zig's -lunwind, and the target is Zig's to be told.
    # (`sb4` writes these again, with the same names, once it is built.)
    for kind in cc c++ ar ranlib; do
        name=$kind
        [ "$kind" = "c++" ] && name=cpp
        {
            printf '#!/bin/sh\n'
            printf 'export ZIG_GLOBAL_CACHE_DIR=%s ZIG_LOCAL_CACHE_DIR=%s\n' "'$tc/cache'" "'$tc/cache'"
            case $kind in
                cc|c++)
                    printf 'n=$#; i=0\nwhile [ $i -lt $n ]; do a=$1; shift; i=$((i+1))\n'
                    printf '  case $a in -lgcc_s|-lgcc_eh) set -- "$@" -lunwind ;; -lgcc|--target=*) ;; -target) shift; i=$((i+1)) ;; *) set -- "$@" "$a" ;; esac\ndone\n'
                    printf 'exec %s %s -target %s-linux-gnu.%s -fno-sanitize=undefined "$@"\n' "'$zig'" "$kind" "$arch" "$GLIBC" ;;
                *) printf 'exec %s %s "$@"\n' "'$zig'" "$kind" ;;
            esac
        } > "$tc/bin/faceship-$name"
        chmod 755 "$tc/bin/faceship-$name"
    done
    triple="$arch-unknown-linux-gnu"
    env=$(printf '%s' "$triple" | tr '-' '_')
    esc=$(printf '%s' "$tc" | sed 's/\\/\\\\/g; s/"/\\"/g')
    mkdir -p .cargo
    if [ -f .cargo/config.toml ] && ! grep -q '>>> faceship toolchain' .cargo/config.toml; then
        echo ".cargo/config.toml has settings of its own: add the toolchain to it as README.md says, or remove it." >&2
        exit 1
    fi
    cat > .cargo/config.toml <<EOF
# >>> faceship toolchain: written by Faceship's setup; delete these lines to build with the system's compiler
[target.$triple]
linker = "$esc/bin/faceship-cc"

[env]
CC_$env = "$esc/bin/faceship-cc"
CXX_$env = "$esc/bin/faceship-cpp"
AR_$env = "$esc/bin/faceship-ar"
RANLIB_$env = "$esc/bin/faceship-ranlib"
# The TLS library builds with the C compiler, and needs no CMake.
AWS_LC_SYS_CMAKE_BUILDER = "0"
# <<< faceship toolchain
EOF
}

if grep -q '>>> faceship toolchain' .cargo/config.toml 2>/dev/null && [ -x "toolchain/zig-$ZIG_VERSION/zig" ]; then
    : # set up already, by this script or by `sb4`
elif [ "$(uname -s)" != Linux ]; then
    # (On a Mac the compiler is Apple's: its installer opens, and this is run again after it.)
    cc_works || { xcode-select --install 2>/dev/null || true; echo "Apple's command line tools are needed: let their installer finish, then run this again." >&2; exit 1; }
elif ! cc_works; then
    bootstrap_toolchain
fi

cargo build --release --quiet -p sb4
exec target/release/sb4 "$@"
