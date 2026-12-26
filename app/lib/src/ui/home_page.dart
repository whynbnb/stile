import 'dart:async';

import 'package:flutter/material.dart';

import '../app_preferences.dart';
import '../engine.dart';
import '../localization.dart';
import '../models.dart';
import 'settings_page.dart';

class HomePage extends StatefulWidget {
  const HomePage({super.key, required this.controller, required this.preferences});

  final EngineController controller;
  final AppPreferences preferences;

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

  void _openSettings() {
    Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => SettingsPage(
          preferences: widget.preferences,
          engineVersion: widget.controller.version,
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final c = widget.controller;
    final l = context.strings;
    return AnimatedBuilder(
      animation: c,
      builder: (context, _) {
        return Scaffold(
          appBar: AppBar(
            title: const Text('Stile'),
            actions: [
              Center(
                child: Padding(
                  padding: const EdgeInsets.only(right: 4),
                  child: Text('v${c.version}', style: Theme.of(context).textTheme.labelMedium),
                ),
              ),
              IconButton(
                tooltip: l.settings,
                icon: const Icon(Icons.settings),
                onPressed: _openSettings,
              ),
            ],
          ),
          body: SafeArea(
            child: LayoutBuilder(
              builder: (context, constraints) {
                final wide = constraints.maxWidth >= 840;
                final padding = constraints.maxWidth >= 1200 ? 24.0 : 16.0;
                if (!wide) {
                  return ListView(
                    padding: EdgeInsets.all(padding),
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
                  );
                }
                return Center(
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(maxWidth: 1280),
                    child: SingleChildScrollView(
                      padding: EdgeInsets.all(padding),
                      child: Row(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Expanded(
                            flex: 5,
                            child: Column(
                              children: [
                                _connectionCard(context, c),
                                const SizedBox(height: 12),
                                _serverCard(context, c),
                                const SizedBox(height: 12),
                                _tunnelCard(context, c),
                              ],
                            ),
                          ),
                          const SizedBox(width: 16),
                          Expanded(
                            flex: 4,
                            child: Column(
                              children: [
                                _statsCard(context, c),
                                const SizedBox(height: 12),
                                _logsCard(context, c, logHeight: 360),
                              ],
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                );
              },
            ),
          ),
        );
      },
    );
  }

  Widget _connectionCard(BuildContext context, EngineController c) {
    final scheme = Theme.of(context).colorScheme;
    final l = context.strings;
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
                        c.running ? l.connected : l.disconnected,
                        style: Theme.of(context).textTheme.titleMedium,
                      ),
                      Text(
                        c.running
                            ? l.tunUp(c.tunName ?? '-', l.formatDuration(c.uptime))
                            : l.notTunnelled,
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
                  l.engineError(c.error!),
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
              label: Text(c.running ? l.disconnect : l.connect),
            ),
          ],
        ),
      ),
    );
  }

  Widget _serverCard(BuildContext context, EngineController c) {
    final l = context.strings;
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(l.proxy, style: Theme.of(context).textTheme.titleMedium),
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
                    decoration: InputDecoration(
                      labelText: l.server,
                      hintText: l.serverHint,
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
                    decoration: InputDecoration(labelText: l.port),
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
                    decoration: InputDecoration(labelText: l.usernameOptional),
                    onChanged: (v) => c.settings.username = v,
                  ),
                ),
                const SizedBox(width: 12),
                Expanded(
                  child: TextField(
                    controller: _pass,
                    enabled: !c.running,
                    obscureText: true,
                    decoration: InputDecoration(labelText: l.passwordOptional),
                    onChanged: (v) => c.settings.password = v,
                  ),
                ),
              ],
            ),
            SwitchListTile(
              contentPadding: EdgeInsets.zero,
              title: Text(l.forwardUdp),
              subtitle: Text(l.forwardUdpHint),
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
    final l = context.strings;
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(l.tunnel, style: Theme.of(context).textTheme.titleMedium),
            const SizedBox(height: 12),
            DropdownButtonFormField<DnsMode>(
              key: ValueKey(s.dnsMode),
              initialValue: s.dnsMode,
              decoration: InputDecoration(labelText: l.dnsMode),
              items: DnsMode.values
                  .map((m) => DropdownMenuItem(value: m, child: Text(l.dnsModeLabel(m))))
                  .toList(),
              onChanged: c.running
                  ? null
                  : (v) {
                      c.update(() => s.dnsMode = v ?? s.dnsMode);
                    },
            ),
            Padding(
              padding: const EdgeInsets.only(top: 6),
              child: Text(l.dnsModeHint(s.dnsMode), style: Theme.of(context).textTheme.bodySmall),
            ),
            if (s.dnsMode == DnsMode.tunnel) ...[
              const SizedBox(height: 12),
              TextField(
                controller: _dnsServer,
                enabled: !c.running,
                decoration: InputDecoration(labelText: l.resolver),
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
              title: Text(l.enableIpv6),
              subtitle: Text(l.enableIpv6Hint),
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
                title: Text(l.manageRoutes),
                subtitle: Text(l.manageRoutesHint),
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
                decoration: InputDecoration(
                  labelText: l.interfaceName,
                  hintText: l.interfaceNameHint,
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
              decoration: InputDecoration(
                labelText: l.extraBypass,
                hintText: l.extraBypassHint,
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
    final l = context.strings;
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(l.statistics, style: Theme.of(context).textTheme.titleMedium),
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

  Widget _logsCard(BuildContext context, EngineController c, {double logHeight = 240}) {
    final l = context.strings;
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              children: [
                Text(l.logs, style: Theme.of(context).textTheme.titleMedium),
                const Spacer(),
                TextButton(onPressed: c.clearLogs, child: Text(l.clear)),
              ],
            ),
            SizedBox(
              height: logHeight,
              child: c.logs.isEmpty
                  ? Center(child: Text(l.noLogs))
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

}
