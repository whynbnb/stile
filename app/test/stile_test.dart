import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:stile/src/models.dart';

void main() {
  test('settings serialise to the engine JSON schema', () {
    final s = AppSettings(
      proxyKind: ProxyKind.socks5,
      server: 'proxy.example.com',
      port: 1080,
      username: 'bob',
      password: 'secret',
      dnsMode: DnsMode.fakeIp,
      mtu: 1400,
      bypass: '192.168.0.0/16\n10.0.0.0/8',
    );

    final json = jsonDecode(s.encode()) as Map<String, dynamic>;
    expect(json['proxy']['kind'], 'socks5');
    expect(json['proxy']['server'], 'proxy.example.com');
    expect(json['proxy']['port'], 1080);
    expect(json['proxy']['username'], 'bob');
    expect(json['dns']['mode'], 'fake_ip');
    expect(json['tun']['mtu'], 1400);
    expect(json['route']['bypass'], ['192.168.0.0/16', '10.0.0.0/8']);
  });

  test('android override disables route management', () {
    final s = AppSettings();
    final json = jsonDecode(s.encode(overrideRouteManagement: false)) as Map<String, dynamic>;
    expect(json['route']['manage'], false);
  });
}
