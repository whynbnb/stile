import 'dart:convert';

/// Upstream proxy protocol.
enum ProxyKind { socks5, http }

/// DNS handling strategy (mirrors the Rust `DnsMode`).
enum DnsMode { fakeIp, tunnel, disabled }

extension ProxyKindX on ProxyKind {
  String get wire => this == ProxyKind.http ? 'http' : 'socks5';
  String get label => this == ProxyKind.http ? 'HTTP' : 'SOCKS5';
}

extension DnsModeX on DnsMode {
  String get wire => switch (this) {
        DnsMode.fakeIp => 'fake_ip',
        DnsMode.tunnel => 'tunnel',
        DnsMode.disabled => 'disabled',
      };

  String get label => switch (this) {
        DnsMode.fakeIp => 'Fake-IP (recommended)',
        DnsMode.tunnel => 'Tunnel via proxy',
        DnsMode.disabled => 'Disabled',
      };

  String get hint => switch (this) {
        DnsMode.fakeIp =>
          'Queries are answered locally with reserved addresses; the proxy '
              'resolves the real names. No DNS leak.',
        DnsMode.tunnel =>
          'Queries are forwarded to a resolver through the proxy (DNS over TCP).',
        DnsMode.disabled => 'DNS is proxied like any other UDP/TCP flow.',
      };
}

/// All user-tunable settings, serialisable to the engine's JSON schema.
class AppSettings {
  ProxyKind proxyKind;
  String server;
  int port;
  String username;
  String password;
  bool udp;

  DnsMode dnsMode;
  String dnsServer;

  bool ipv6;
  int mtu;
  String tunName;

  bool manageRoutes;
  bool autoBypassProxy;
  String bypass;

  String logLevel;

  AppSettings({
    this.proxyKind = ProxyKind.socks5,
    this.server = '127.0.0.1',
    this.port = 1080,
    this.username = '',
    this.password = '',
    this.udp = true,
    this.dnsMode = DnsMode.fakeIp,
    this.dnsServer = '1.1.1.1:53',
    this.ipv6 = false,
    this.mtu = 1400,
    this.tunName = '',
    this.manageRoutes = true,
    this.autoBypassProxy = true,
    this.bypass = '',
    this.logLevel = 'info',
  });

  List<String> get bypassList => bypass
      .split(RegExp(r'[\n,]'))
      .map((s) => s.trim())
      .where((s) => s.isNotEmpty)
      .toList();

  /// Accept `host`, `host:port`, or a full
  /// `scheme://[user[:pass]@]host:port` and fold it into the individual fields.
  ///
  /// This makes the simple "Server" text field forgiving when the user pastes
  /// the same URL they use for `curl --proxy`.
  void normalizeProxy() {
    var input = server.trim();
    if (input.isEmpty) return;

    if (input.contains('://')) {
      final scheme = input.substring(0, input.indexOf('://')).toLowerCase();
      if (scheme.startsWith('http')) {
        proxyKind = ProxyKind.http;
      } else if (scheme.startsWith('socks')) {
        proxyKind = ProxyKind.socks5;
      }
      input = input.substring(input.indexOf('://') + 3);
    }

    final at = input.lastIndexOf('@');
    if (at >= 0) {
      final creds = input.substring(0, at);
      input = input.substring(at + 1);
      final colon = creds.indexOf(':');
      if (colon >= 0) {
        if (username.isEmpty) username = Uri.decodeComponent(creds.substring(0, colon));
        if (password.isEmpty) password = Uri.decodeComponent(creds.substring(colon + 1));
      } else if (username.isEmpty) {
        username = Uri.decodeComponent(creds);
      }
    }

    if (input.startsWith('[')) {
      // [IPv6]:port
      final end = input.indexOf(']');
      if (end > 0) {
        final rest = input.substring(end + 1);
        if (rest.startsWith(':')) {
          final p = int.tryParse(rest.substring(1));
          if (p != null) port = p;
        }
        input = input.substring(1, end);
      }
    } else {
      // Only treat the final colon as a port separator; bare IPv6 addresses
      // (more than one colon) are left untouched and should be bracketed.
      final lastColon = input.lastIndexOf(':');
      if (lastColon > 0 && input.indexOf(':') == lastColon) {
        final p = int.tryParse(input.substring(lastColon + 1));
        if (p != null) {
          port = p;
          input = input.substring(0, lastColon);
        }
      }
    }

    server = input.trim();
  }

  /// Build the JSON document consumed by `stile_start`.
  ///
  /// [overrideRouteManagement] lets the Android build force `manage = false`
  /// because `VpnService` owns the routing table there.
  Map<String, dynamic> toEngineJson({bool? overrideRouteManagement}) {
    final proxy = <String, dynamic>{
      'kind': proxyKind.wire,
      'server': server.trim(),
      'port': port,
      'udp': udp,
    };
    if (username.isNotEmpty) proxy['username'] = username;
    if (password.isNotEmpty) proxy['password'] = password;

    return {
      'proxy': proxy,
      'dns': {
        'mode': dnsMode.wire,
        'server': dnsServer.trim(),
        'fake_ipv4': '198.18.0.0/15',
        'fake_ipv6': 'fdfe:dcba:9876::/48',
        'fake_ip_max': 8192,
        'fake_ip_ttl': 600,
      },
      'tun': {
        'name': tunName.trim().isEmpty ? null : tunName.trim(),
        'address': '10.0.0.1',
        'netmask': '255.255.255.0',
        'address_v6': 'fd00::1',
        'mtu': mtu,
        'enable_ipv6': ipv6,
      },
      'route': {
        'manage': overrideRouteManagement ?? manageRoutes,
        'auto_bypass_proxy': autoBypassProxy,
        'bypass': bypassList,
      },
      'log_level': logLevel,
    };
  }

  String encode({bool? overrideRouteManagement}) =>
      jsonEncode(toEngineJson(overrideRouteManagement: overrideRouteManagement));

  Map<String, dynamic> toPrefs() => {
        'proxyKind': proxyKind.name,
        'server': server,
        'port': port,
        'username': username,
        'password': password,
        'udp': udp,
        'dnsMode': dnsMode.name,
        'dnsServer': dnsServer,
        'ipv6': ipv6,
        'mtu': mtu,
        'tunName': tunName,
        'manageRoutes': manageRoutes,
        'autoBypassProxy': autoBypassProxy,
        'bypass': bypass,
        'logLevel': logLevel,
      };

  static AppSettings fromPrefs(Map<String, dynamic> json) {
    final s = AppSettings();
    s.proxyKind = ProxyKind.values.firstWhere(
      (e) => e.name == json['proxyKind'],
      orElse: () => ProxyKind.socks5,
    );
    s.dnsMode = DnsMode.values.firstWhere(
      (e) => e.name == json['dnsMode'],
      orElse: () => DnsMode.fakeIp,
    );
    s.server = json['server'] as String? ?? s.server;
    s.port = (json['port'] as num?)?.toInt() ?? s.port;
    s.username = json['username'] as String? ?? '';
    s.password = json['password'] as String? ?? '';
    s.udp = json['udp'] as bool? ?? true;
    s.dnsServer = json['dnsServer'] as String? ?? s.dnsServer;
    s.ipv6 = json['ipv6'] as bool? ?? false;
    s.mtu = (json['mtu'] as num?)?.toInt() ?? 1400;
    s.tunName = json['tunName'] as String? ?? '';
    s.manageRoutes = json['manageRoutes'] as bool? ?? true;
    s.autoBypassProxy = json['autoBypassProxy'] as bool? ?? true;
    s.bypass = json['bypass'] as String? ?? '';
    s.logLevel = json['logLevel'] as String? ?? 'info';
    return s;
  }
}

/// Traffic counters reported by the engine.
class EngineStats {
  final int rxBytes;
  final int txBytes;
  final int tcpTotal;
  final int udpTotal;
  final int dnsQueries;
  final int activeTcp;
  final int activeUdp;

  const EngineStats({
    this.rxBytes = 0,
    this.txBytes = 0,
    this.tcpTotal = 0,
    this.udpTotal = 0,
    this.dnsQueries = 0,
    this.activeTcp = 0,
    this.activeUdp = 0,
  });

  static const zero = EngineStats();

  factory EngineStats.fromJson(Map<String, dynamic> json) => EngineStats(
        rxBytes: (json['rx_bytes'] as num?)?.toInt() ?? 0,
        txBytes: (json['tx_bytes'] as num?)?.toInt() ?? 0,
        tcpTotal: (json['tcp_connections_total'] as num?)?.toInt() ?? 0,
        udpTotal: (json['udp_sessions_total'] as num?)?.toInt() ?? 0,
        dnsQueries: (json['dns_queries_total'] as num?)?.toInt() ?? 0,
        activeTcp: (json['active_tcp'] as num?)?.toInt() ?? 0,
        activeUdp: (json['active_udp'] as num?)?.toInt() ?? 0,
      );
}

class LogLine {
  final int level;
  final String message;
  LogLine(this.level, this.message);
}

class EngineStatus {
  final bool running;
  final String? tunName;
  final EngineStats stats;
  const EngineStatus({required this.running, this.tunName, this.stats = EngineStats.zero});
}

class StartResult {
  final bool ok;
  final String? tunName;
  final String? error;
  const StartResult({required this.ok, this.tunName, this.error});
}
