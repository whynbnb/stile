import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:isolate';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'ffi/stile_ffi.dart';
import 'models.dart';

/// Platform-independent engine facade.
abstract class StileEngine {
  Future<StartResult> start(AppSettings settings);
  Future<void> stop();
  Future<EngineStatus> status();
  Future<List<LogLine>> drainLogs();
  String get version;
}

/// Desktop/macOS/Linux/Windows engine backed by `dart:ffi`.
class DesktopEngine implements StileEngine {
  DesktopEngine([StileFfi? ffi]) : _ffi = ffi ?? StileFfi.open();

  final StileFfi _ffi;

  @override
  String get version => _ffi.version;

  @override
  Future<StartResult> start(AppSettings settings) async {
    final encoded = settings.encode();
    // Keep the UI isolate responsive while TUN/routes/proxy resolution run.
    final raw = await Isolate.run(() => StileFfi.open().start(encoded));
    return _decodeStart(raw);
  }

  @override
  Future<void> stop() async {
    await Isolate.run(() => StileFfi.open().stop());
  }

  @override
  Future<EngineStatus> status() async => _decodeStatus(_ffi.status());

  @override
  Future<List<LogLine>> drainLogs() async => _ffi
      .drainLogs()
      .map((e) => LogLine((e['level'] as num?)?.toInt() ?? 0, e['message'] as String? ?? ''))
      .toList();
}

/// Android engine: the TUN descriptor comes from `VpnService`, so starting is
/// routed through a platform channel into Kotlin.
class AndroidEngine implements StileEngine {
  static const _channel = MethodChannel('stile/vpn');

  @override
  String get version => kAppVersion;

  @override
  Future<StartResult> start(AppSettings settings) async {
    final config = settings.toEngineJson(overrideRouteManagement: false);

    // Resolve a hostname proxy *before* the VPN is up. Once the tunnel owns the
    // DNS path, `lookup_host` would return a fake-IP and the proxy connection
    // would be sent to the wrong place.
    final host = settings.server.trim();
    if (host.isNotEmpty && InternetAddress.tryParse(host) == null) {
      try {
        final addrs = await InternetAddress.lookup(host);
        if (addrs.isNotEmpty) {
          final v4 = addrs.where((a) => a.type == InternetAddressType.IPv4);
          final chosen = v4.isNotEmpty ? v4.first : addrs.first;
          (config['proxy'] as Map<String, dynamic>)['server'] = chosen.address;
        }
      } catch (_) {
        // Leave it as-is; the engine will log a resolution error.
      }
    }

    String? res;
    try {
      res = await _channel.invokeMethod<String>('start', {
        // Android's VpnService owns the routing table.
        'config': jsonEncode(config),
        'ipv6': settings.ipv6,
        'mtu': settings.mtu,
      }).timeout(const Duration(seconds: 25));
    } on TimeoutException {
      res = jsonEncode({
        'ok': false,
        'error': 'timed out waiting for the VPN service',
      });
    } catch (e) {
      res = jsonEncode({'ok': false, 'error': '$e'});
    }
    return _decodeStart(res ?? '{}');
  }

  @override
  Future<void> stop() async {
    try {
      await _channel
          .invokeMethod<void>('stop')
          .timeout(const Duration(seconds: 10));
    } on TimeoutException {
      // The service may already have been torn down by the system.
    }
  }

  @override
  Future<EngineStatus> status() async {
    final res = await _channel.invokeMethod<String>('status');
    return _decodeStatus(res ?? '{}');
  }

  @override
  Future<List<LogLine>> drainLogs() async {
    try {
      final raw = await _channel.invokeMethod<String>('logs');
      if (raw == null || raw.isEmpty) return const [];
      final decoded = jsonDecode(raw);
      if (decoded is! List) return const [];
      return decoded.map((e) {
        final m = e as Map<String, dynamic>;
        return LogLine(
          (m['level'] as num?)?.toInt() ?? 0,
          m['message'] as String? ?? '',
        );
      }).toList();
    } catch (_) {
      return const [];
    }
  }
}

StileEngine createEngine() => Platform.isAndroid ? AndroidEngine() : DesktopEngine();

StartResult _decodeStart(String raw) {
  final map = jsonDecode(raw) as Map<String, dynamic>;
  return StartResult(
    ok: map['ok'] == true,
    tunName: map['tun_name'] as String?,
    error: map['error'] as String?,
  );
}

EngineStatus _decodeStatus(String raw) {
  final map = jsonDecode(raw) as Map<String, dynamic>;
  return EngineStatus(
    running: map['running'] == true,
    tunName: map['tun_name'] as String?,
    stats: EngineStats.fromJson((map['stats'] as Map?)?.cast<String, dynamic>() ?? const {}),
  );
}

/// UI-facing state holder.
class EngineController extends ChangeNotifier {
  EngineController({StileEngine? engine}) : _engine = engine ?? createEngine();

  final StileEngine _engine;

  AppSettings settings = AppSettings();
  bool running = false;
  bool busy = false;
  String? error;
  String? tunName;
  EngineStats stats = EngineStats.zero;
  DateTime? startedAt;
  final List<LogLine> logs = [];
  int settingsRevision = 0;

  Timer? _poll;

  String get version => _engine.version;
  bool get isAndroid => Platform.isAndroid;

  Duration get uptime => startedAt == null ? Duration.zero : DateTime.now().difference(startedAt!);

  Future<void> load() async {
    try {
      final prefs = await SharedPreferences.getInstance();
      final raw = prefs.getString('settings');
      if (raw != null) {
        settings = AppSettings.fromPrefs(jsonDecode(raw) as Map<String, dynamic>);
      }
      final st = await _engine.status();
      if (st.running) {
        running = true;
        tunName = st.tunName;
        startedAt = DateTime.now();
        _startPolling();
      }
    } catch (e) {
      error = 'initialisation failed: $e';
    }
    notifyListeners();
  }

  Future<void> save() async {
    try {
      final prefs = await SharedPreferences.getInstance();
      await prefs.setString('settings', jsonEncode(settings.toPrefs()));
    } catch (_) {}
  }

  Future<void> start() async {
    if (busy || running) return;
    busy = true;
    error = null;

    // Accept a pasted `socks5://user:pass@host:port` URL as well as plain
    // host/port fields.
    settings.normalizeProxy();
    settingsRevision++;
    if (settings.server.isEmpty) {
      error = 'proxy server must not be empty';
      busy = false;
      notifyListeners();
      return;
    }
    if (settings.port <= 0 || settings.port > 65535) {
      error = 'proxy port must be between 1 and 65535';
      busy = false;
      notifyListeners();
      return;
    }

    notifyListeners();
    await save();
    try {
      final res = await _engine.start(settings);
      if (res.ok) {
        running = true;
        tunName = res.tunName;
        startedAt = DateTime.now();
        _startPolling();
      } else {
        error = res.error ?? 'failed to start the engine';
      }
    } catch (e) {
      error = '$e';
    }
    busy = false;
    notifyListeners();
  }

  Future<void> stop() async {
    if (busy) return;
    busy = true;
    notifyListeners();
    try {
      await _engine.stop();
    } catch (e) {
      error = '$e';
    }
    running = false;
    _poll?.cancel();
    _poll = null;
    busy = false;
    notifyListeners();
  }

  Future<void> toggle() => running ? stop() : start();

  /// Apply a settings mutation and notify listeners (used by the UI).
  void update(void Function() change) {
    change();
    notifyListeners();
  }

  void clearLogs() {
    logs.clear();
    notifyListeners();
  }

  void _startPolling() {
    _poll ??= Timer.periodic(const Duration(seconds: 1), (_) => _tick());
    unawaited(_tick());
  }

  Future<void> _tick() async {
    try {
      final st = await _engine.status();
      stats = st.stats;
      if (!st.running && running) {
        running = false;
        _poll?.cancel();
        _poll = null;
      }
      final fresh = await _engine.drainLogs();
      if (fresh.isNotEmpty) {
        logs.insertAll(0, fresh.reversed);
        if (logs.length > 500) logs.removeRange(500, logs.length);
      }
    } catch (_) {
      // Transient ABI/JSON hiccups must not kill the UI.
    }
    notifyListeners();
  }

  @override
  void dispose() {
    _poll?.cancel();
    super.dispose();
  }
}
