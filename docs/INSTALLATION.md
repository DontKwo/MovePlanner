# Desktop Installation Guide

Install and run MovePlanner natively on your desktop without browser setup.

## Platform Installation Instructions

### Windows

1. Download `MovePlanner-Windows.exe` from the [Latest Release](https://github.com/DontKwo/MovePlanner/releases/latest).
2. Double-click to launch. If Microsoft Defender SmartScreen prompts because the binary is unsigned, choose More info and then Run anyway if you trust the download from the official repository.

### macOS

Native Apple Silicon and Intel desktop builds can be compiled directly from source via Tauri v2, or you can run the identical engine directly in Safari via the [Live Web App](https://dontkwo.github.io/MovePlanner/).

### Linux

1. Download `MovePlanner-Linux.tar.gz` from the [Latest Release](https://github.com/DontKwo/MovePlanner/releases/latest).
2. Extract with `tar -xzf MovePlanner-Linux.tar.gz`, mark executable (`chmod +x MovePlanner-Linux`), and run `./MovePlanner-Linux`. Ensure WebKitGTK 4.1 libraries are installed on your distribution.

## Related Documentation

- [Project Overview](../README.md)
- [User Guide](USER_GUIDE.md)
- [Android APK Installation Guide](APK_INSTALLATION.md)
- [MIT License](../LICENSE)
