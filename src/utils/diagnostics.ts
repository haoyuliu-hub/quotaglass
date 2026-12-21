import type { AccountState, DashboardState, ErrorKind, ServiceQuota } from '../types';
import { formatRelativeTime } from './format';

export type DiagnosticActionType = 'relogin' | 'open_slot' | 'retry' | 'settings' | 'none';

export interface DiagnosticDetail {
  title: string;
  summary: string;
  nextStep: string;
  actionType: DiagnosticActionType;
  actionLabel: string;
}

export function describeErrorKind(
  kind: ErrorKind | null | undefined,
  service: ServiceQuota,
  nowUnix: number,
): DiagnosticDetail {
  const lastOk = service.fetched_at ? formatRelativeTime(service.fetched_at, nowUnix) : '未知';
  switch (kind) {
    case 'auth_expired':
      return {
        title: '登录已失效',
        summary: `需要重新登录，上次成功：${lastOk}`,
        nextStep: '暂停高频重试，点击下方重新授权或导入新凭证',
        actionType: 'relogin',
        actionLabel: '前往重新登录',
      };
    case 'rate_limited':
      return {
        title: '服务限制请求',
        summary: service.retry_after_secs
          ? `触发限流，建议 ${service.retry_after_secs} 秒后重试`
          : '触发平台限流，已保留上次读数',
        nextStep: '请稍后重试，连续点击会自动合并为单次请求',
        actionType: 'retry',
        actionLabel: '稍后重试',
      };
    case 'bridge_disconnected':
      return {
        title: '网页桥接未同步',
        summary: '尚未收到该账号对应的最新网页数据',
        nextStep: '打开对应浏览器标签页并确认扩展已启用',
        actionType: 'open_slot',
        actionLabel: '打开网页槽位',
      };
    case 'identity_mismatch':
      return {
        title: '账号身份不一致',
        summary: '网页槽位登录账号与当前卡片不匹配，已隔离网页额度',
        nextStep: '请在设置中核对 /u/N 槽位或重新绑定正确账号',
        actionType: 'settings',
        actionLabel: '核对槽位设置',
      };
    case 'schema_changed':
      return {
        title: '暂时无法识别读数',
        summary: `接口返回格式变化，已保留上次记录（${lastOk}），不会用 0% 代替`,
        nextStep: '可复制下方脱敏诊断信息用于排查解析样例',
        actionType: 'retry',
        actionLabel: '重新检测',
      };
    case 'timeout':
      return {
        title: '单服务请求超时',
        summary: `该项暂未更新，其余账号不受影响（上次成功：${lastOk}）`,
        nextStep: '仅重试此账号，若持续超时请检查代理或网络',
        actionType: 'retry',
        actionLabel: '重试此账号',
      };
    case 'network_offline':
      return {
        title: '网络不可用',
        summary: `当前显示离线缓存（上次成功：${lastOk}）`,
        nextStep: '恢复联网后自动分批刷新，避免同时拥堵',
        actionType: 'retry',
        actionLabel: '重试连接',
      };
    case 'config_required':
      return {
        title: '尚未配置凭证',
        summary: '此服务需要导入凭证或填写 API Key 后才能获取',
        nextStep: '前往账号设置完成连接',
        actionType: 'settings',
        actionLabel: '去配置',
      };
    default:
      return {
        title: '暂未更新',
        summary: `服务暂时异常，上次成功：${lastOk}`,
        nextStep: '可尝试单账号刷新或查看脱敏诊断信息',
        actionType: 'retry',
        actionLabel: '立即重试',
      };
  }
}

/**
 * Generates strictly redacted diagnostic text containing NO email, custom label,
 * local filesystem path, full URL, request body, or credential material.
 */
export function buildRedactedDiagnostic(
  account: AccountState,
  dashboard: DashboardState,
  nowUnix: number,
  appVersion = '0.8.1',
): string {
  const bridgeAge =
    dashboard.bridge_last_seen != null
      ? formatRelativeTime(dashboard.bridge_last_seen, nowUnix)
      : 'never';

  const serviceLines = account.services.map((svc) => {
    const updated = formatRelativeTime(svc.fetched_at, nowUnix);
    return `- service=${svc.service_id} status=${svc.status} provenance=${svc.provenance} error_kind=${svc.error_kind ?? 'none'} windows=${svc.windows.length} updated=${updated}`;
  });

  return [
    'QuotaGlass Redacted Diagnostic',
    `app_version: ${appVersion}`,
    'platform: windows',
    `provider_kind: ${account.config.kind}`,
    `connected: ${account.connected}`,
    `config_version: ${account.config.config_version ?? 1}`,
    `bridge_registered: ${dashboard.bridge_registered}`,
    `bridge_connected: ${dashboard.bridge_connected}`,
    `bridge_last_seen: ${bridgeAge}`,
    `agy_cli_detected: ${dashboard.agy_cli_detected}`,
    `global_offline: ${dashboard.is_offline}`,
    `degraded_count: ${dashboard.degraded_count ?? 0}`,
    'services:',
    ...(serviceLines.length > 0 ? serviceLines : ['- none']),
  ].join('\n');
}
