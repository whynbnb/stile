import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';

import 'models.dart';

/// Hand-written UI strings so the app has no runtime translation assets.
class AppStrings {
  const AppStrings(this.locale);

  final Locale locale;

  bool get _zh => locale.languageCode == 'zh';

  String _pick(String en, String zh) => _zh ? zh : en;

  String get settings => _pick('Settings', '设置');
  String get theme => _pick('Theme', '主题');
  String get themeSystem => _pick('System', '系统');
  String get themeDark => _pick('Dark', '深色');
  String get themeLight => _pick('Light', '浅色');
  String get language => _pick('Language', '语言');
  String get languageSystem => _pick('System', '系统');
  String get languageChinese => '中文';
  String get languageEnglish => 'English';

  String get connected => _pick('Connected', '已连接');
  String get disconnected => _pick('Disconnected', '未连接');
  String tunUp(String name, String duration) =>
      _pick('TUN $name · up $duration', 'TUN $name · 已连接 $duration');
  String get notTunnelled =>
      _pick('Traffic is not being tunnelled', '流量当前未经过隧道');
  String get connect => _pick('Connect', '连接');
  String get disconnect => _pick('Disconnect', '断开');

  String get proxy => _pick('Proxy', '代理');
  String get server => _pick('Server', '服务器');
  String get serverHint =>
      _pick('host/IP, or socks5://host:port', '主机/IP，或 socks5://host:port');
  String get port => _pick('Port', '端口');
  String get usernameOptional => _pick('Username (optional)', '用户名（可选）');
  String get passwordOptional => _pick('Password (optional)', '密码（可选）');
  String get forwardUdp => _pick('Forward UDP (SOCKS5)', '转发 UDP（SOCKS5）');
  String get forwardUdpHint => _pick('QUIC, games and voice need this', 'QUIC、游戏和语音通话需要此功能');

  String get tunnel => _pick('Tunnel', '隧道');
  String get dnsMode => _pick('DNS mode', 'DNS 模式');
  String dnsModeLabel(DnsMode mode) => switch (mode) {
        DnsMode.fakeIp => _pick('Fake-IP (recommended)', 'Fake-IP（推荐）'),
        DnsMode.tunnel => _pick('Tunnel via proxy', '通过代理隧穿'),
        DnsMode.disabled => _pick('Disabled', '禁用'),
      };
  String dnsModeHint(DnsMode mode) => switch (mode) {
        DnsMode.fakeIp => _pick(
            'Queries are answered locally with reserved addresses; the proxy '
                'resolves the real names. No DNS leak.',
            '查询在本地用保留地址直接应答，真实域名由代理端解析，不会泄漏 DNS。'),
        DnsMode.tunnel => _pick(
            'Queries are forwarded to a resolver through the proxy (DNS over TCP).',
            '查询通过代理以 DNS-over-TCP 转发给解析器。'),
        DnsMode.disabled => _pick(
            'DNS is proxied like any other UDP/TCP flow.',
            'DNS 与普通 UDP/TCP 流量一样直接走代理。'),
      };
  String get resolver => _pick('Resolver (host:port)', '解析器（host:port）');
  String get enableIpv6 => _pick('Enable IPv6 (dual stack)', '启用 IPv6（双栈）');
  String get enableIpv6Hint => _pick('Leave off to avoid IPv6 leaks', '关闭以避免 IPv6 泄漏');
  String get manageRoutes => _pick('Manage OS routes', '管理系统路由');
  String get manageRoutesHint => _pick(
      'Adds split default routes and bypasses the proxy',
      '添加拆分默认路由并绕过代理地址');
  String get interfaceName => _pick('Interface name (optional)', '接口名称（可选）');
  String get interfaceNameHint => _pick('e.g. utun7 or stile0', '例如 utun7 或 stile0');
  String get extraBypass => _pick('Extra bypass networks', '额外绕过网段');
  String get extraBypassHint => '192.168.0.0/16, 10.0.0.0/8';

  String get statistics => _pick('Statistics', '统计');
  String get logs => _pick('Logs', '日志');
  String get clear => _pick('Clear', '清空');
  String get noLogs => _pick('No log lines yet', '暂无日志');

  String get about => _pick('About', '关于');
  String get aboutStile => _pick('About Stile', '关于 Stile');
  String get appTagline => _pick('SOCKS5 / HTTP proxy → TUN/VPN', 'SOCKS5 / HTTP 代理 → TUN/VPN');
  String get appDescription => _pick(
      'A cross-platform SOCKS5 / HTTP proxy → TUN/VPN client for Android, '
          'Windows, macOS and Linux, built with Flutter for the UI and Rust '
          'for the network engine.',
      '跨平台 SOCKS5 / HTTP 代理 → TUN/VPN 客户端，支持 Android、Windows、'
          'macOS 和 Linux；界面基于 Flutter，网络引擎基于 Rust。');
  String get versionLabel => _pick('Version', '版本');
  String get engineVersionLabel => _pick('Engine version', '引擎版本');
  String get techStack => _pick('Flutter UI · Rust network engine', 'Flutter 界面 · Rust 网络引擎');
  String get repository => _pick('Repository', '代码仓库');
  String get copyLink => _pick('Copy link', '复制链接');
  String get linkCopied => _pick('Repository link copied', '已复制仓库链接');
  String get license => _pick('License', '许可证');
  String get licenseName => _pick('GNU General Public License v3.0 (GPLv3)',
      'GNU 通用公共许可证 v3.0（GPLv3）');
  String get viewLicense => _pick('View', '查看');
  String get close => _pick('Close', '关闭');
  String get licenseLoadFailed =>
      _pick('Could not load license text', '无法加载许可证文本');
  String get openSourceStatement => _pick(
      'Stile is free and open-source software licensed under the GNU General '
          'Public License v3.0 (GPLv3). You may use, study, share and modify '
          'it under the terms of that license.',
      'Stile 是基于 GNU 通用公共许可证 v3.0（GPLv3）发布的自由开源软件，'
          '可在该许可证条款下自由使用、研究、分享和修改。');
  String get credits => _pick('Credits', '致谢');
  String get vibeCodingCredit => _pick(
      'Vibe Coded with (DeepSeek V4.1 Flash 1214 / OpenCode / HITL)',
      'Vibe Coding而成（DeepSeek V4.1 Flash 1214 / OpenCode / HITL）');
  String get copyright => _pick('Copyright © 2026 whynbnb', '版权所有 © 2026 whynbnb');

  String formatDuration(Duration d) {
    final h = d.inHours;
    final m = d.inMinutes % 60;
    final s = d.inSeconds % 60;
    if (_zh) {
      if (h > 0) return '$h小时 $m分';
      if (m > 0) return '$m分 $s秒';
      return '$s秒';
    }
    if (h > 0) return '${h}h ${m}m';
    if (m > 0) return '${m}m ${s}s';
    return '${s}s';
  }

  /// Translates known engine/platform error messages; unknown errors pass through.
  String engineError(String raw) {
    if (!_zh) return raw;
    const initialisationPrefix = 'initialisation failed: ';
    if (raw.startsWith(initialisationPrefix)) {
      return '初始化失败：${raw.substring(initialisationPrefix.length)}';
    }
    return switch (raw) {
      'proxy server must not be empty' => '代理服务器不能为空',
      'proxy port must be between 1 and 65535' => '代理端口必须在 1 到 65535 之间',
      'failed to start the engine' => '引擎启动失败',
      'VPN permission denied' => 'VPN 权限被拒绝',
      'VpnService.establish() failed' => '创建 VPN 服务失败',
      _ => raw,
    };
  }
}

class AppStringsDelegate extends LocalizationsDelegate<AppStrings> {
  const AppStringsDelegate();

  @override
  bool isSupported(Locale locale) =>
      const ['en', 'zh'].contains(locale.languageCode);

  @override
  Future<AppStrings> load(Locale locale) =>
      SynchronousFuture(AppStrings(locale));

  @override
  bool shouldReload(AppStringsDelegate old) => false;
}

extension AppStringsContext on BuildContext {
  AppStrings get strings =>
      Localizations.of<AppStrings>(this, AppStrings) ??
      const AppStrings(Locale('en'));
}
