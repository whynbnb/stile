import 'dart:async';

import 'package:flutter/material.dart';

import '../engine.dart';
import '../models.dart';

class HomePage extends StatefulWidget {
  const HomePage({super.key, required this.controller});

  final EngineController controller;

  @override
  State<HomePage> createState() => _HomePageState();
}

class _HomePageState extends State<HomePage> {
  late final TextEditingController _server;
  late final TextEditingController _port;
  late final TextEditingController _user;
  late final TextEditingController _pass;
  late final TextEditingController _dnsServer;
  late final TextEditingController _bypass;
  late final TextEditingController _tunName;

  bool _hydrated = false;
  int _seenRevision = 0;

  @override
  void initState() {
    super.initState();
    final s = widget.controller.settings;
    _server = TextEditingController(text: s.server);
    _port = TextEditingController(text: s.port.toString());
    _user = TextEditingController(text: s.username);
    _pass = TextEditingController(text: s.password);
    _dnsServer = TextEditingController(text: s.dnsServer);
    _bypass = TextEditingController(text: s.bypass);
    _tunName = TextEditingController(text: s.tunName);
    widget.controller.addListener(_onControllerChanged);
  }

  void _onControllerChanged() {
    final c = widget.controller;
    if (_hydrated && c.settingsRevision == _seenRevision) return;
    _hydrated = true;
    _seenRevision = c.settingsRevision;
    final s = c.settings;
    _server.text = s.server;
    _port.text = s.port.toString();
    _user.text = s.username;
    _pass.text = s.password;
    _dnsServer.text = s.dnsServer;
    _bypass.text = s.bypass;
    _tunName.text = s.tunName;
  }

  @override
  void dispose() {
    widget.controller.removeListener(_onControllerChanged);
    for (final c in [_server, _port, _user, _pass, _dnsServer, _bypass, _tunName]) {
      c.dispose();
    }
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final c = widget.controller;
    return AnimatedBuilder(
      animation: c,
      builder: (context, _) {
        return Scaffold(
          appBar: AppBar(
            title: const Text('Stile'),
            actions: [
              Center(
                child: Padding(
                  padding: const EdgeInsets.only(right: 16),
                  child: Text('v${c.version}', style: Theme.of(context).textTheme.labelMedium),
                ),
              ),
            ],
          ),
          body: ListView(
            padding: const EdgeInsets.all(16),
            children: [
              _connectionCard(context, c),
              const SizedBox(height: 12),
              _serverCard(context, c),
              const SizedBox(height: 12),
              _tunnelCard(context, c),
              const SizedBox(height: 12),
              _statsCard(context, c),
              const SizedBox(height: 12),
              _logsCard(context, c),
            ],
          ),
        );
      },
    );
  }

  Widget _connectionCard(BuildContext context, EngineController c) {
    final scheme = Theme.of(context).colorScheme;
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Row(
              children: [
                Icon(
                  c.running ? Icons.lock : Icons.lock_open,
                  color: c.running ? Colors.green : scheme.outline,
                ),
                const SizedBox(width: 12),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        c.running ? 'Connected' : 'Disconnected',
                        style: Theme.of(context).textTheme.titleMedium,
                      ),
                      Text(
                        c.running
                            ? 'TUN ${c.tunName ?? '-'} · up ${_formatDuration(c.uptime)}'
                            : 'Traffic is not being tunnelled',
                        style: Theme.of(context).textTheme.bodySmall,
                      ),
                    ],
                  ),
                ),
              ],
            ),
            if (c.error != null) ...[
              const SizedBox(height: 12),
              Container(
                padding: const EdgeInsets.all(10),
                decoration: BoxDecoration(
                  color: scheme.errorContainer,
                  borderRadius: BorderRadius.circular(8),
                ),
                child: Text(
                  c.error!,
                  style: TextStyle(color: scheme.onErrorContainer),
                  maxLines: 4,
                  overflow: TextOverflow.ellipsis,
                ),
              ),
            ],
            const SizedBox(height: 16),
            FilledButton.icon(
              onPressed: c.busy
                  ? null
                  : () {
                      unawaited(c.toggle());
                    },
              icon: c.busy
                  ? const SizedBox(
                      width: 18,
                      height: 18,
                      child: CircularProgressIndicator(strokeWidth: 2),
                    )
                  : Icon(c.running ? Icons.stop : Icons.play_arrow),
              label: Text(c.running ? 'Disconnect' : 'Connect'),
            ),
          ],
        ),
      ),
    );
  }

  Widget _serverCard(BuildContext context, EngineController c) {
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text('Proxy', style: Theme.of(context).textTheme.titleMedium),
            const SizedBox(height: 12),
            SegmentedButton<ProxyKind>(
              segments: const [
                ButtonSegment(value: ProxyKind.socks5, label: Text('SOCKS5')),
                ButtonSegment(value: ProxyKind.http, label: Text('HTTP')),
              ],
              selected: {c.settings.proxyKind},
              onSelectionChanged: c.running
                  ? null
                  : (value) {
                      c.update(() => c.settings.proxyKind = value.first);
                    },
            ),
            const SizedBox(height: 12),
            Row(
              children: [
                Expanded(
                  flex: 3,
                  child: TextField(
                    controller: _server,
                    enabled: !c.running,
                    decoration: const InputDecoration(
                      labelText: 'Server',
                      hintText: 'host/IP, or socks5://host:port',
                    ),
                    onChanged: (v) => c.settings.server = v,
                  ),
                ),
                const SizedBox(width: 12),
                Expanded(
                  child: TextField(
                    controller: _port,
                    enabled: !c.running,
                    keyboardType: TextInputType.number,
                    decoration: const InputDecoration(labelText: 'Port'),
                    onChanged: (v) => c.settings.port = int.tryParse(v) ?? c.settings.port,
                  ),
                ),
              ],
            ),
            const SizedBox(height: 12),
            Row(
              children: [
                Expanded(
                  child: TextField(
                    controller: _user,
                    enabled: !c.running,
                    decoration: const InputDecoration(labelText: 'Username (optional)'),
                    onChanged: (v) => c.settings.username = v,
                  ),
                ),
                const SizedBox(width: 12),
                Expanded(
                  child: TextField(
                    controller: _pass,
                    enabled: !c.running,
                    obscureText: true,
                    decoration: const InputDecoration(labelText: 'Password (optional)'),
                    onChanged: (v) => c.settings.password = v,
                  ),
                ),
              ],
            ),
            SwitchListTile(
              contentPadding: EdgeInsets.zero,
              title: const Text('Forward UDP (SOCKS5)'),
              subtitle: const Text('QUIC, games and voice need this'),
              value: c.settings.udp,
              onChanged: c.running || c.settings.proxyKind == ProxyKind.http
                  ? null
                  : (v) {
                      c.update(() => c.settings.udp = v);
                    },
            ),
          ],
        ),
      ),
    );
  }

  Widget _tunnelCard(BuildContext context, EngineController c) {
    final s = c.settings;
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text('Tunnel', style: Theme.of(context).textTheme.titleMedium),
            const SizedBox(height: 12),
            DropdownButtonFormField<DnsMode>(
              initialValue: s.dnsMode,
              decoration: const InputDecoration(labelText: 'DNS mode'),
              items: DnsMode.values
                  .map((m) => DropdownMenuItem(value: m, child: Text(m.label)))
                  .toList(),
              onChanged: c.running
                  ? null
                  : (v) {
                      c.update(() => s.dnsMode = v ?? s.dnsMode);
                    },
            ),
            Padding(
              padding: const EdgeInsets.only(top: 6),
              child: Text(s.dnsMode.hint, style: Theme.of(context).textTheme.bodySmall),
            ),
            if (s.dnsMode == DnsMode.tunnel) ...[
              const SizedBox(height: 12),
              TextField(
                controller: _dnsServer,
                enabled: !c.running,
                decoration: const InputDecoration(labelText: 'Resolver (host:port)'),
                onChanged: (v) => s.dnsServer = v,
              ),
            ],
            const SizedBox(height: 8),
            Row(
              children: [
                const Text('MTU'),
                Expanded(
                  child: Slider(
                    value: s.mtu.toDouble(),
                    min: 1280,
                    max: 1500,
                    divisions: 22,
                    label: '${s.mtu}',
                    onChanged: c.running
                        ? null
                        : (v) {
                            c.update(() => s.mtu = v.round());
                          },
                  ),
                ),
                SizedBox(width: 44, child: Text('${s.mtu}', textAlign: TextAlign.end)),
              ],
            ),
            SwitchListTile(
              contentPadding: EdgeInsets.zero,
              title: const Text('Enable IPv6 (dual stack)'),
              subtitle: const Text('Leave off to avoid IPv6 leaks'),
              value: s.ipv6,
              onChanged: c.running
                  ? null
                  : (v) {
                      c.update(() => s.ipv6 = v);
                    },
            ),
            if (!c.isAndroid) ...[
              SwitchListTile(
                contentPadding: EdgeInsets.zero,
                title: const Text('Manage OS routes'),
                subtitle: const Text('Adds split default routes and bypasses the proxy'),
                value: s.manageRoutes,
                onChanged: c.running
                    ? null
                    : (v) {
                        c.update(() => s.manageRoutes = v);
                      },
              ),
              TextField(
                controller: _tunName,
                enabled: !c.running,
                decoration: const InputDecoration(
                  labelText: 'Interface name (optional)',
                  hintText: 'e.g. utun7 or stile0',
                ),
                onChanged: (v) => s.tunName = v,
              ),
            ],
            const SizedBox(height: 12),
            TextField(
              controller: _bypass,
              enabled: !c.running,
              minLines: 1,
              maxLines: 3,
              decoration: const InputDecoration(
                labelText: 'Extra bypass networks',
                hintText: '192.168.0.0/16, 10.0.0.0/8',
              ),
              onChanged: (v) => s.bypass = v,
            ),
          ],
        ),
      ),
    );
  }

  Widget _statsCard(BuildContext context, EngineController c) {
    final st = c.stats;
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text('Statistics', style: Theme.of(context).textTheme.titleMedium),
            const SizedBox(height: 12),
            Wrap(
              spacing: 8,
              runSpacing: 8,
              children: [
                _stat(context, Icons.south, 'RX', _formatBytes(st.rxBytes)),
                _stat(context, Icons.north, 'TX', _formatBytes(st.txBytes)),
                _stat(context, Icons.swap_vert, 'TCP', '${st.activeTcp} / ${st.tcpTotal}'),
                _stat(context, Icons.bolt, 'UDP', '${st.activeUdp} / ${st.udpTotal}'),
                _stat(context, Icons.dns, 'DNS', '${st.dnsQueries}'),
              ],
            ),
          ],
        ),
      ),
    );
  }

  Widget _stat(BuildContext context, IconData icon, String label, String value) {
    return Chip(
      avatar: Icon(icon, size: 16),
      label: Text('$label  $value'),
      visualDensity: VisualDensity.compact,
    );
  }

  Widget _logsCard(BuildContext context, EngineController c) {
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              children: [
                Text('Logs', style: Theme.of(context).textTheme.titleMedium),
                const Spacer(),
                TextButton(onPressed: c.clearLogs, child: const Text('Clear')),
              ],
            ),
            SizedBox(
              height: 240,
              child: c.logs.isEmpty
                  ? const Center(child: Text('No log lines yet'))
                  : ListView.builder(
                      itemCount: c.logs.length,
                      itemBuilder: (context, i) {
                        final line = c.logs[i];
                        return Padding(
                          padding: const EdgeInsets.symmetric(vertical: 1),
                          child: Text(
                            line.message,
                            style: TextStyle(
                              fontFamily: 'monospace',
                              fontSize: 11,
                              color: _logColor(context, line.level),
                            ),
                          ),
                        );
                      },
                    ),
            ),
          ],
        ),
      ),
    );
  }

  Color _logColor(BuildContext context, int level) {
    final scheme = Theme.of(context).colorScheme;
    return switch (level) {
      1 => scheme.error,
      2 => Colors.orange,
      4 || 5 => scheme.outline,
      _ => scheme.onSurface,
    };
  }

  String _formatBytes(int bytes) {
    const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
    double value = bytes.toDouble();
    var unit = 0;
    while (value >= 1024 && unit < units.length - 1) {
      value /= 1024;
      unit++;
    }
    return '${value.toStringAsFixed(value >= 100 || unit == 0 ? 0 : 1)} ${units[unit]}';
  }

  String _formatDuration(Duration d) {
    final h = d.inHours;
    final m = d.inMinutes % 60;
    final s = d.inSeconds % 60;
    if (h > 0) return '${h}h ${m}m';
    if (m > 0) return '${m}m ${s}s';
    return '${s}s';
  }
}
