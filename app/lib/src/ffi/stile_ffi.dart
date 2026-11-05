import 'dart:convert';
import 'dart:ffi';
import 'dart:io';

import 'package:ffi/ffi.dart';

typedef _StartNative = Pointer<Utf8> Function(Pointer<Utf8>, Int32);
typedef _StartDart = Pointer<Utf8> Function(Pointer<Utf8>, int);
typedef _NoArgNative = Pointer<Utf8> Function();
typedef _NoArgDart = Pointer<Utf8> Function();
typedef _VersionNative = Pointer<Utf8> Function();
typedef _VersionDart = Pointer<Utf8> Function();
typedef _VoidNative = Void Function();
typedef _VoidDart = void Function();
typedef _FreeNative = Void Function(Pointer<Utf8>);
typedef _FreeDart = void Function(Pointer<Utf8>);

/// Thin wrapper over the `stile` C ABI (see `rust/stile-ffi/stile.h`).
class StileFfi {
  final DynamicLibrary _lib;

  late final _start = _lib.lookupFunction<_StartNative, _StartDart>('stile_start');
  late final _stop = _lib.lookupFunction<_VoidNative, _VoidDart>('stile_stop');
  late final _status = _lib.lookupFunction<_NoArgNative, _NoArgDart>('stile_status');
  late final _drainLogs = _lib.lookupFunction<_NoArgNative, _NoArgDart>('stile_drain_logs');
  late final _version = _lib.lookupFunction<_VersionNative, _VersionDart>('stile_version');
  late final _free = _lib.lookupFunction<_FreeNative, _FreeDart>('stile_free_string');

  StileFfi._(this._lib);

  /// Locate and open the native library.
  ///
  /// Override the path with `--dart-define=STILE_LIB=/abs/path/to/libstile.so`.
  factory StileFfi.open() {
    const override = String.fromEnvironment('STILE_LIB');
    if (override.isNotEmpty) {
      return StileFfi._(DynamicLibrary.open(override));
    }
    if (Platform.isMacOS) {
      for (final name in const ['libstile.dylib', '@rpath/libstile.dylib']) {
        try {
          return StileFfi._(DynamicLibrary.open(name));
        } catch (_) {
          // try the next candidate
        }
      }
      return StileFfi._(DynamicLibrary.process());
    }
    if (Platform.isLinux) {
      return StileFfi._(DynamicLibrary.open('libstile.so'));
    }
    if (Platform.isWindows) {
      return StileFfi._(DynamicLibrary.open('stile.dll'));
    }
    return StileFfi._(DynamicLibrary.process());
  }

  String get version => _version().toDartString();

  String start(String configJson, {int tunFd = -1}) {
    final ptr = configJson.toNativeUtf8();
    try {
      return _take(_start(ptr, tunFd));
    } finally {
      malloc.free(ptr);
    }
  }

  void stop() => _stop();

  String status() => _take(_status());

  List<Map<String, dynamic>> drainLogs() {
    final raw = _take(_drainLogs());
    if (raw.isEmpty) return const [];
    final decoded = jsonDecode(raw);
    if (decoded is! List) return const [];
    return decoded.cast<Map<String, dynamic>>();
  }

  String _take(Pointer<Utf8> ptr) {
    if (ptr == nullptr) return '';
    final text = ptr.toDartString();
    _free(ptr);
    return text;
  }
}
