import { useEffect, useState } from 'react';
import { Button, Glass, SegmentedControl, Slider, Switch } from 'glisse';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import {
  Bell,
  FolderOpen,
  Globe,
  KeyRound,
  Plus,
  RefreshCw,
  ShieldCheck,
  Sliders,
  Trash2,
  Users,
} from 'lucide-react';
import {
  type AccountConfig,
  type AccountKind,
  type AgyMode,
  type AppSettings,
  type DashboardState,
  PROVIDER_META,
  type ThemeMode,
} from '../types';
import { accountMetricLabel, applyThemeWithSuppression } from '../utils/format';
import { ProviderGlyph } from './BrandIcons';

type SectionId = 'accounts' | 'bridge' | 'appearance' | 'notifications' | 'about';

const ALL_KINDS: AccountKind[] = [
  'open_ai',
  'google',
  'claude',
  'grok',
  'copilot',
  'deep_seek',
  'open_router',
  'moonshot',
  'custom',
];

export function SettingsWindow() {
  const [dashboard, setDashboard] = useState<DashboardState | null>(null);
  const [tab, setTab] = useState<SectionId>('accounts');
  const [notice, setNotice] = useState<{ kind: 'ok' | 'err'; text: string } | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);

  // Add account builder state (supports unlimited accounts across all 9 providers).
  const [newKind, setNewKind] = useState<AccountKind>('claude');
  const [newLabel, setNewLabel] = useState('');
  const [showAddForm, setShowAddForm] = useState(false);

  // Per-account API token input drafts (cleared immediately after save to Windows Credential Manager).
  const [tokenDrafts, setTokenDrafts] = useState<Record<string, string>>({});

  // Optional Google OAuth client config.
  const [clientId, setClientId] = useState('');
  const [clientSecret, setClientSecret] = useState('');

  useEffect(() => {
    document.body.classList.add('settings-mode');
    void invoke<DashboardState>('get_dashboard_state').then((snap) => {
      setDashboard(snap);
      applyThemeWithSuppression(
        snap.settings.theme,
        snap.settings.glass_opacity,
        snap.settings.enable_refraction,
      );
    });
    const unlisten = listen<DashboardState>('dashboard-updated', (e) => {
      setDashboard(e.payload);
      applyThemeWithSuppression(
        e.payload.settings.theme,
        e.payload.settings.glass_opacity,
        e.payload.settings.enable_refraction,
      );
    });
    return () => {
      document.body.classList.remove('settings-mode');
      void unlisten.then((fn) => fn());
    };
  }, []);

  const flash = (kind: 'ok' | 'err', text: string) => {
    setNotice({ kind, text });
    window.setTimeout(() => setNotice(null), 5000);
  };

  const updateSettings = async (patch: Partial<AppSettings>) => {
    if (!dashboard) return;
    const next = { ...dashboard.settings, ...patch };
    try {
      const updated = await invoke<DashboardState>('save_settings', { settings: next });
      setDashboard(updated);
      applyThemeWithSuppression(
        updated.settings.theme,
        updated.settings.glass_opacity,
        updated.settings.enable_refraction,
      );
    } catch (e) {
      flash('err', String(e));
    }
  };

  const handleCreateAccount = async () => {
    if (!dashboard) return;
    const sameKindCount = dashboard.accounts.filter((a) => a.config.kind === newKind).length;
    const label =
      newLabel.trim() || `${PROVIDER_META[newKind].defaultLabel} #${sameKindCount + 1}`;
    const cfg: AccountConfig = {
      id: `${newKind}-${Date.now()}`,
      kind: newKind,
      label,
      email: null,
      plan_label: null,
      enabled: true,
      sort_order: dashboard.accounts.length,
      google_browser_slot: newKind === 'google' || newKind === 'grok' ? sameKindCount : null,
      agy_mode: 'auto',
      agy_profile_dir: null,
      enable_legacy_gemini_cli: false,
      region: newKind === 'moonshot' ? 'cn' : null,
      custom_endpoint: newKind === 'custom' ? '' : null,
      custom_json_path: newKind === 'custom' ? 'data.balance' : null,
      custom_unit: newKind === 'custom' ? 'USD' : null,
    };
    try {
      const updated = await invoke<DashboardState>('upsert_account', { account: cfg });
      setDashboard(updated);
      setNewLabel('');
      setShowAddForm(false);
      flash('ok', `已添加账号：${label}`);
    } catch (e) {
      flash('err', String(e));
    }
  };

  const handleUpsertAccount = async (cfg: AccountConfig) => {
    try {
      const updated = await invoke<DashboardState>('upsert_account', { account: cfg });
      setDashboard(updated);
    } catch (e) {
      flash('err', String(e));
    }
  };

  const handleSaveToken = async (accountId: string, kind: AccountKind) => {
    const token = (tokenDrafts[accountId] ?? '').trim();
    if (!token) {
      flash('err', '请输入有效的 API Key 或 OAuth Token');
      return;
    }
    setBusyId(accountId);
    try {
      const updated = await invoke<DashboardState>('save_account_api_key', {
        accountId,
        kind,
        token,
      });
      setDashboard(updated);
      setTokenDrafts((prev) => ({ ...prev, [accountId]: '' }));
      flash('ok', '凭证已安全保存至 Windows 凭据管理器并完成校验');
    } catch (e) {
      flash('err', String(e));
    } finally {
      setBusyId(null);
    }
  };

  const handleImportFile = async (
    accountId: string,
    command: 'import_codex_local' | 'import_claude_local' | 'import_grok_local' | 'import_google_oauth_json',
    pickFile: boolean,
  ) => {
    let selectedPath: string | null = null;
    if (pickFile) {
      const selected = await open({
        title: '选择本地凭证 JSON 文件',
        filters: [{ name: 'JSON', extensions: ['json'] }],
      });
      if (!selected || typeof selected !== 'string') return;
      selectedPath = selected;
    }
    setBusyId(accountId);
    try {
      const payload =
        command === 'import_google_oauth_json'
          ? { accountId, filePath: selectedPath }
          : { accountId, customPath: selectedPath };
      const updated = await invoke<DashboardState>(command, payload);
      setDashboard(updated);
      flash('ok', '凭证已安全导入 Windows 凭据管理器');
    } catch (e) {
      flash('err', String(e));
    } finally {
      setBusyId(null);
    }
  };

  const handleGoogleLogin = async (accountId: string) => {
    setBusyId(accountId);
    try {
      const updated = await invoke<DashboardState>('start_google_oauth_login', { accountId });
      setDashboard(updated);
      flash('ok', 'Google OAuth 授权成功并已刷新额度');
    } catch (e) {
      flash('err', String(e));
    } finally {
      setBusyId(null);
    }
  };

  const handleSaveOAuthClient = async () => {
    try {
      const updated = await invoke<DashboardState>('save_google_oauth_client_config', {
        clientId,
        clientSecret,
      });
      setDashboard(updated);
      setClientId('');
      setClientSecret('');
      flash('ok', 'Google OAuth Client 已保存至 Windows 凭据管理器');
    } catch (e) {
      flash('err', String(e));
    }
  };

  const handleRegisterBridge = async () => {
    try {
      const manifest = await invoke<string>('register_browser_bridge');
      flash('ok', `已注册 Native Messaging 主机：${manifest}`);
    } catch (e) {
      flash('err', String(e));
    }
  };

  if (!dashboard) {
    return (
      <div style={{ padding: 36, color: 'var(--text-secondary)', fontSize: 13 }}>
        正在加载 QuotaGlass 设置...
      </div>
    );
  }

  const navItems: { id: SectionId; label: string; icon: React.ReactNode }[] = [
    { id: 'accounts', label: '账号管理', icon: <Users size={15} /> },
    { id: 'bridge', label: 'Browser Bridge', icon: <Globe size={15} /> },
    { id: 'appearance', label: '液态玻璃与悬浮窗', icon: <Sliders size={15} /> },
    { id: 'notifications', label: '刷新与通知', icon: <Bell size={15} /> },
    { id: 'about', label: '关于与开源', icon: <ShieldCheck size={15} /> },
  ];

  return (
    <div style={{ position: 'relative', height: '100vh', overflow: 'hidden' }}>
      {/* Ambient optical mesh marked for Glisse real-time refraction */}
      <div className="settings-backdrop" data-glisse-backdrop="" />

      <div
        style={{
          position: 'relative',
          zIndex: 1,
          display: 'grid',
          gridTemplateColumns: '220px minmax(0, 1fr)',
          height: '100vh',
        }}
      >
        {/* Glisse glass sidebar */}
        <aside style={{ padding: '18px 14px', display: 'flex', flexDirection: 'column', gap: 10 }}>
          <Glass
            variant="regular"
            style={{
              height: '100%',
              borderRadius: 24,
              padding: '18px 12px',
              display: 'flex',
              flexDirection: 'column',
              gap: 6,
            }}
          >
            <div style={{ padding: '0 10px 14px' }}>
              <div style={{ fontSize: 16, fontWeight: 700, letterSpacing: '-0.025em' }}>
                QuotaGlass
              </div>
              <div style={{ fontSize: 11, color: 'var(--text-tertiary)', marginTop: 2 }}>
                不限账号 · {dashboard.accounts.length} 个已配置
              </div>
            </div>

            {navItems.map((item) => (
              <button
                key={item.id}
                type="button"
                className="glass-tab"
                data-active={tab === item.id}
                onClick={() => setTab(item.id)}
                style={{
                  width: '100%',
                  justifyContent: 'flex-start',
                  padding: '9px 12px',
                  borderRadius: 12,
                  fontSize: 13,
                  fontWeight: tab === item.id ? 600 : 480,
                }}
              >
                {item.icon}
                <span>{item.label}</span>
              </button>
            ))}

            <div style={{ marginTop: 'auto', padding: '10px 8px 2px', fontSize: 10, color: 'var(--text-tertiary)', lineHeight: 1.5, whiteSpace: 'nowrap' }}>
              UI 材质：0kzh/glisse (MIT)
              <br />
              凭证：Windows 凭据管理器
            </div>
          </Glass>
        </aside>

        {/* Scrollable main pane */}
        <main
          className="island-scroll"
          style={{ padding: '22px 26px 32px 10px', display: 'flex', flexDirection: 'column', gap: 16 }}
        >
          {notice && (
            <div
              className={notice.kind === 'ok' ? 'badge-ok' : 'badge-crit'}
              style={{ padding: '9px 14px', borderRadius: 14, fontSize: 12.5, fontWeight: 550 }}
            >
              {notice.text}
            </div>
          )}

          {tab === 'accounts' && (
            <>
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12 }}>
                <div>
                  <h1 style={{ fontSize: 19, fontWeight: 700, margin: 0, letterSpacing: '-0.02em' }}>
                    订阅与 API 账号管理
                  </h1>
                  <p style={{ fontSize: 12.5, color: 'var(--text-tertiary)', margin: '4px 0 0' }}>
                    支持 1 个、10 个或任意数量账号，覆盖 OpenAI / Google / Claude / Grok / Copilot / DeepSeek / OpenRouter / Moonshot / 自定义 AI。
                  </p>
                </div>
                <Button
                  variant="filled"
                  icon={<Plus size={14} />}
                  style={{ whiteSpace: 'nowrap', flexShrink: 0 }}
                  onClick={() => setShowAddForm((v) => !v)}
                >
                  添加账号
                </Button>
              </div>

              {showAddForm && (
                <Glass variant="regular" style={{ borderRadius: 20, padding: 16, display: 'flex', flexDirection: 'column', gap: 12 }}>
                  <div style={{ fontSize: 13.5, fontWeight: 620 }}>添加新 AI 账号（无数量上限）</div>
                  <div style={{ display: 'grid', gridTemplateColumns: 'repeat(3, minmax(0, 1fr))', gap: 7 }}>
                    {ALL_KINDS.map((k) => {
                      const meta = PROVIDER_META[k];
                      const active = newKind === k;
                      return (
                        <button
                          key={k}
                          type="button"
                          onClick={() => setNewKind(k)}
                          style={{
                            display: 'flex',
                            alignItems: 'center',
                            gap: 8,
                            padding: '8px 10px',
                            borderRadius: 12,
                            border: active ? `1px solid ${meta.accent}` : '1px solid var(--glass-border-subtle)',
                            background: active ? 'var(--glass-surface-hover)' : 'var(--glass-surface)',
                            color: 'var(--text-primary)',
                            cursor: 'pointer',
                            textAlign: 'left',
                          }}
                        >
                          <span style={{ color: meta.accent, display: 'flex', flexShrink: 0 }}>
                            <ProviderGlyph kind={k} size={14} />
                          </span>
                          <span style={{ fontSize: 12, fontWeight: 600 }}>{meta.name}</span>
                        </button>
                      );
                    })}
                  </div>
                  <div style={{ fontSize: 11.5, color: 'var(--text-tertiary)' }}>
                    {PROVIDER_META[newKind].desc}
                  </div>
                  <div style={{ display: 'flex', gap: 8 }}>
                    <input
                      className="qg-input"
                      style={{ flex: 1 }}
                      placeholder={`显示名称（默认：${PROVIDER_META[newKind].defaultLabel}）`}
                      value={newLabel}
                      onChange={(e) => setNewLabel(e.target.value)}
                    />
                    <Button variant="filled" onClick={() => void handleCreateAccount()}>
                      确认添加
                    </Button>
                    <Button variant="glass" onClick={() => setShowAddForm(false)}>
                      取消
                    </Button>
                  </div>
                </Glass>
              )}

              {dashboard.accounts.map((acc) => {
                const kind = acc.config.kind;
                const meta = PROVIDER_META[kind];
                const isBusy = busyId === acc.config.id;
                const isTokenProvider =
                  kind === 'grok' ||
                  kind === 'copilot' ||
                  kind === 'deep_seek' ||
                  kind === 'open_router' ||
                  kind === 'moonshot' ||
                  kind === 'custom';

                return (
                  <div
                    key={acc.config.id}
                    className="settings-card-glass"
                    style={{ padding: 16, display: 'flex', flexDirection: 'column', gap: 11 }}
                  >
                    <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 10 }}>
                      <div style={{ display: 'flex', alignItems: 'center', gap: 10, minWidth: 0 }}>
                        <span
                          style={{
                            width: 34,
                            height: 34,
                            borderRadius: 11,
                            background: 'var(--glass-surface)',
                            border: '1px solid var(--glass-border-subtle)',
                            display: 'flex',
                            alignItems: 'center',
                            justifyContent: 'center',
                            color: meta.accent,
                            flexShrink: 0,
                          }}
                        >
                          <ProviderGlyph kind={kind} size={16} />
                        </span>
                        <div style={{ minWidth: 0 }}>
                          <div style={{ fontSize: 13.5, fontWeight: 640 }}>
                            {acc.config.label}{' '}
                            <span style={{ fontSize: 11, fontWeight: 480, color: 'var(--text-tertiary)' }}>
                              · {meta.name}
                            </span>
                          </div>
                          <div style={{ fontSize: 11.5, color: 'var(--text-tertiary)' }}>
                            {acc.config.email ?? (acc.connected ? '已授权' : '未连接')} · 当前读数{' '}
                            <span className="tabular-nums">{accountMetricLabel(acc)}</span>
                          </div>
                        </div>
                      </div>

                      <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexShrink: 0 }}>
                        <Button
                          size="sm"
                          loading={isBusy}
                          icon={<RefreshCw size={12.5} />}
                          onClick={() => void invoke('refresh_account', { accountId: acc.config.id })}
                        >
                          刷新
                        </Button>
                        {acc.connected && (
                          <Button
                            size="sm"
                            destructive
                            onClick={() =>
                              void invoke('remove_account_credentials', {
                                accountId: acc.config.id,
                                kind: acc.config.kind,
                              })
                            }
                          >
                            解绑
                          </Button>
                        )}
                        <Button
                          size="sm"
                          icon={<Trash2 size={12.5} />}
                          aria-label={`删除 ${acc.config.label}`}
                          onClick={() => void invoke('delete_account', { accountId: acc.config.id })}
                        />
                      </div>
                    </div>

                    {kind === 'open_ai' && (
                      <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8 }}>
                        <Button
                          size="sm"
                          variant="filled"
                          icon={<KeyRound size={12.5} />}
                          onClick={() => void handleImportFile(acc.config.id, 'import_codex_local', false)}
                        >
                          从本机 Codex 导入 (~/.codex/auth.json)
                        </Button>
                        <Button
                          size="sm"
                          onClick={() => void handleImportFile(acc.config.id, 'import_codex_local', true)}
                        >
                          选择其他 auth.json
                        </Button>
                      </div>
                    )}

                    {kind === 'claude' && (
                      <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8 }}>
                        <Button
                          size="sm"
                          variant="filled"
                          icon={<KeyRound size={12.5} />}
                          onClick={() => void handleImportFile(acc.config.id, 'import_claude_local', false)}
                        >
                          从本机 Claude Code 导入 (~/.claude/.credentials.json)
                        </Button>
                        <Button
                          size="sm"
                          onClick={() => void handleImportFile(acc.config.id, 'import_claude_local', true)}
                        >
                          选择其他凭证 JSON
                        </Button>
                      </div>
                    )}

                    {kind === 'google' && (
                      <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
                        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8 }}>
                          <Button
                            size="sm"
                            variant="filled"
                            icon={<KeyRound size={12.5} />}
                            onClick={() => void handleGoogleLogin(acc.config.id)}
                          >
                            Google OAuth 浏览器授权
                          </Button>
                          <Button
                            size="sm"
                            onClick={() => void handleImportFile(acc.config.id, 'import_google_oauth_json', true)}
                          >
                            导入 oauth_creds.json
                          </Button>
                        </div>

                        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 10 }}>
                          <label style={{ display: 'flex', flexDirection: 'column', gap: 4, fontSize: 11, color: 'var(--text-secondary)' }}>
                            Antigravity 采集模式
                            <select
                              className="qg-select"
                              value={acc.config.agy_mode}
                              onChange={(e) =>
                                void handleUpsertAccount({
                                  ...acc.config,
                                  agy_mode: e.target.value as AgyMode,
                                })
                              }
                            >
                              <option value="auto">自动（Cloud Code OAuth / 回退 agy CLI）</option>
                              <option value="o_auth_cloud_code">仅 Cloud Code OAuth</option>
                              <option value="local_cli">仅本地 agy CLI</option>
                            </select>
                          </label>
                          <label style={{ display: 'flex', flexDirection: 'column', gap: 4, fontSize: 11, color: 'var(--text-secondary)' }}>
                            Gemini App / 网页端槽位 (/u/N)
                            <select
                              className="qg-select"
                              value={acc.config.google_browser_slot ?? 0}
                              onChange={(e) =>
                                void handleUpsertAccount({
                                  ...acc.config,
                                  google_browser_slot: Number(e.target.value),
                                })
                              }
                            >
                              {Array.from({ length: 10 }, (_, n) => (
                                <option key={n} value={n}>
                                  /u/{n}
                                </option>
                              ))}
                            </select>
                          </label>
                        </div>

                        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', fontSize: 11.5, color: 'var(--text-secondary)' }}>
                          <span>启用已退役的 Legacy Gemini CLI（仅 Workspace / 企业版账号）</span>
                          <Switch
                            aria-label="启用 Legacy Gemini CLI"
                            checked={acc.config.enable_legacy_gemini_cli}
                            onCheckedChange={(checked) =>
                              void handleUpsertAccount({
                                ...acc.config,
                                enable_legacy_gemini_cli: checked,
                              })
                            }
                          />
                        </div>
                      </div>
                    )}

                    {isTokenProvider && (
                      <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                        {kind === 'moonshot' && (
                          <div style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 11.5, color: 'var(--text-secondary)' }}>
                            <span>区域：</span>
                            <SegmentedControl
                              aria-label="Moonshot 区域"
                              items={[
                                { value: 'cn', label: '国内 (.cn / CNY)' },
                                { value: 'ai', label: '国际 (.ai / USD)' },
                              ]}
                              value={acc.config.region ?? 'cn'}
                              onValueChange={(region) =>
                                void handleUpsertAccount({ ...acc.config, region })
                              }
                            />
                          </div>
                        )}

                        {kind === 'custom' && (
                          <div style={{ display: 'grid', gridTemplateColumns: '2fr 1fr 0.7fr', gap: 7 }}>
                            <input
                              className="qg-input"
                              placeholder="https://api.example.com/v1/balance"
                              value={acc.config.custom_endpoint ?? ''}
                              onChange={(e) =>
                                void handleUpsertAccount({
                                  ...acc.config,
                                  custom_endpoint: e.target.value,
                                })
                              }
                            />
                            <input
                              className="qg-input"
                              placeholder="JSON 路径 (如 data.balance)"
                              value={acc.config.custom_json_path ?? ''}
                              onChange={(e) =>
                                void handleUpsertAccount({
                                  ...acc.config,
                                  custom_json_path: e.target.value,
                                })
                              }
                            />
                            <input
                              className="qg-input"
                              placeholder="单位 (USD/%)"
                              value={acc.config.custom_unit ?? ''}
                              onChange={(e) =>
                                void handleUpsertAccount({
                                  ...acc.config,
                                  custom_unit: e.target.value,
                                })
                              }
                            />
                          </div>
                        )}

                        <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                          <input
                            type="password"
                            className="qg-input"
                            style={{ flex: 1, minWidth: 200 }}
                            placeholder={`输入 ${meta.name} API Key / Token（仅写入 Windows 凭据管理器）`}
                            value={tokenDrafts[acc.config.id] ?? ''}
                            onChange={(e) =>
                              setTokenDrafts((prev) => ({
                                ...prev,
                                [acc.config.id]: e.target.value,
                              }))
                            }
                          />
                          <Button
                            size="sm"
                            variant="filled"
                            onClick={() => void handleSaveToken(acc.config.id, kind)}
                          >
                            保存并校验
                          </Button>
                          {kind === 'grok' && (
                            <Button
                              size="sm"
                              onClick={() => void handleImportFile(acc.config.id, 'import_grok_local', false)}
                            >
                              导入 ~/.grok/auth.json
                            </Button>
                          )}
                        </div>
                      </div>
                    )}
                  </div>
                );
              })}

              {/* Optional Google OAuth Client Config */}
              <div className="settings-card-glass" style={{ padding: 16, display: 'flex', flexDirection: 'column', gap: 10 }}>
                <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                  <div style={{ fontSize: 13.5, fontWeight: 620 }}>Google OAuth 客户端配置（可选）</div>
                  <span
                    className={dashboard.google_oauth_client_configured ? 'badge-ok' : 'badge-muted'}
                    style={{ fontSize: 10.5, padding: '2px 8px', borderRadius: 999 }}
                  >
                    {dashboard.google_oauth_client_configured ? '已配置' : '未配置'}
                  </span>
                </div>
                <p style={{ fontSize: 12, color: 'var(--text-tertiary)', margin: 0, lineHeight: 1.5 }}>
                  若已安装 Cloud Code / Gemini CLI 会自动发现；否则填入 Google Cloud Desktop OAuth Client ID 与 Secret 后可一键浏览器授权多个 Gemini 账号。
                </p>
                <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 8 }}>
                  <input
                    className="qg-input"
                    placeholder="Client ID (*.apps.googleusercontent.com)"
                    value={clientId}
                    onChange={(e) => setClientId(e.target.value)}
                  />
                  <input
                    className="qg-input"
                    type="password"
                    placeholder="Client Secret"
                    value={clientSecret}
                    onChange={(e) => setClientSecret(e.target.value)}
                  />
                </div>
                <div>
                  <Button size="sm" onClick={() => void handleSaveOAuthClient()}>
                    安全保存 OAuth 客户端
                  </Button>
                </div>
              </div>
            </>
          )}

          {tab === 'bridge' && (
            <Glass variant="regular" style={{ borderRadius: 22, padding: 20, display: 'flex', flexDirection: 'column', gap: 13 }}>
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                <h2 style={{ fontSize: 16.5, fontWeight: 660, margin: 0 }}>
                  Gemini 网页端 & Grok 网页端 Browser Bridge
                </h2>
                <span
                  className={dashboard.bridge_registered ? 'badge-ok' : 'badge-muted'}
                  style={{ fontSize: 11, padding: '2px 8px', borderRadius: 999 }}
                >
                  {dashboard.bridge_registered ? '已注册本地通信' : '未注册'}
                </span>
              </div>
              <p style={{ fontSize: 12.5, color: 'var(--text-secondary)', margin: 0, lineHeight: 1.6 }}>
                Google Gemini App/网页端（独立于 Antigravity）与 Grok 网页端均无公开额度 REST API。本可选扩展（ID: <code>bedomcgdflemoikefopdhhggdkjcebbj</code>）仅通过 Chromium Native Messaging 发送数值比例与重置时间戳，Cookie 与页面 Token 永不离开标签页。
              </p>
              <div style={{ fontSize: 11.5, color: 'var(--text-tertiary)' }}>
                本地缓存目录：{dashboard.bridge_dir}
              </div>
              <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                <Button variant="filled" onClick={() => void handleRegisterBridge()}>
                  一键注册 Native Messaging 主机
                </Button>
                <Button icon={<FolderOpen size={14} />} onClick={() => void invoke('open_bridge_folder')}>
                  打开扩展 / 缓存文件夹
                </Button>
              </div>
              <ol style={{ fontSize: 12.5, color: 'var(--text-secondary)', lineHeight: 1.8, paddingLeft: 18, margin: '4px 0 0' }}>
                <li>点击上方“一键注册 Native Messaging 主机”（免管理员，仅写入 HKCU）。</li>
                <li>打开 <code>chrome://extensions</code> 或 <code>edge://extensions</code> 开启开发者模式并加载 <code>browser-bridge</code>。</li>
                <li>点击浏览器工具栏扩展图标一次授予 <code>nativeMessaging</code> 权限。</li>
                <li>打开 <code>gemini.google.com/u/0</code>、<code>/u/1</code>、<code>/u/2</code> 或 <code>grok.com</code> 即可实时同步。</li>
              </ol>
            </Glass>
          )}

          {tab === 'appearance' && (
            <Glass variant="regular" style={{ borderRadius: 22, padding: 20, display: 'flex', flexDirection: 'column', gap: 15 }}>
              <h2 style={{ fontSize: 16.5, fontWeight: 660, margin: 0 }}>液态玻璃与悬浮窗</h2>
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', fontSize: 12.5 }}>
                <span>外观主题</span>
                <SegmentedControl
                  aria-label="外观主题"
                  items={[
                    { value: 'system', label: '跟随系统' },
                    { value: 'dark', label: '深色' },
                    { value: 'light', label: '浅色' },
                  ]}
                  value={dashboard.settings.theme}
                  onValueChange={(v) => void updateSettings({ theme: v as ThemeMode })}
                />
              </div>

              <div style={{ display: 'flex', flexDirection: 'column', gap: 6, fontSize: 12.5 }}>
                <div style={{ display: 'flex', justifyContent: 'space-between' }}>
                  <span>玻璃不透明度</span>
                  <span className="tabular-nums">{Math.round(dashboard.settings.glass_opacity * 100)}%</span>
                </div>
                <Slider
                  aria-label="玻璃不透明度"
                  min={50}
                  max={96}
                  step={1}
                  value={Math.round(dashboard.settings.glass_opacity * 100)}
                  onValueChange={(v) => void updateSettings({ glass_opacity: v / 100 })}
                />
              </div>

              <SettingToggle
                label="Glisse 光学折射效果（低配 GPU 可关闭）"
                checked={dashboard.settings.enable_refraction}
                onChange={(v) => void updateSettings({ enable_refraction: v })}
              />
              <SettingToggle
                label="展开面板默认使用紧凑多账号视图"
                checked={dashboard.settings.compact_default}
                onChange={(v) => void updateSettings({ compact_default: v })}
              />

              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', fontSize: 12.5 }}>
                <span>展开触发方式</span>
                <SegmentedControl
                  aria-label="展开触发方式"
                  items={[
                    { value: 'hover', label: '悬停展开' },
                    { value: 'click', label: '点击展开' },
                  ]}
                  value={dashboard.settings.expand_trigger}
                  onValueChange={(v) => void updateSettings({ expand_trigger: v as 'hover' | 'click' })}
                />
              </div>

              <SettingToggle
                label="屏幕边缘自动吸附"
                checked={dashboard.settings.edge_docking}
                onChange={(v) => void updateSettings({ edge_docking: v })}
              />
              <SettingToggle
                label="全屏应用 / 游戏自动隐藏"
                checked={dashboard.settings.fullscreen_auto_hide}
                onChange={(v) => void updateSettings({ fullscreen_auto_hide: v })}
              />
              <SettingToggle
                label="全局窗口置顶"
                checked={dashboard.settings.always_on_top}
                onChange={(v) => void updateSettings({ always_on_top: v })}
              />
              <SettingToggle
                label="鼠标穿透模式（可从系统托盘随时关闭）"
                checked={dashboard.settings.click_through}
                onChange={(v) => void updateSettings({ click_through: v })}
              />

              <label style={{ display: 'flex', flexDirection: 'column', gap: 5, fontSize: 12 }}>
                可选：自定义 agy.exe 路径
                <input
                  className="qg-input"
                  placeholder="留空则自动检测 PATH 与默认安装目录"
                  value={dashboard.settings.agy_path ?? ''}
                  onChange={(e) => void updateSettings({ agy_path: e.target.value || null })}
                />
              </label>
            </Glass>
          )}

          {tab === 'notifications' && (
            <Glass variant="regular" style={{ borderRadius: 22, padding: 20, display: 'flex', flexDirection: 'column', gap: 15 }}>
              <h2 style={{ fontSize: 16.5, fontWeight: 660, margin: 0 }}>刷新周期与系统通知</h2>
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', fontSize: 12.5 }}>
                <span>自动刷新周期</span>
                <select
                  className="qg-select"
                  value={dashboard.settings.refresh_interval_secs}
                  onChange={(e) =>
                    void updateSettings({ refresh_interval_secs: Number(e.target.value) })
                  }
                >
                  <option value={120}>每 2 分钟</option>
                  <option value={300}>每 5 分钟（推荐）</option>
                  <option value={600}>每 10 分钟</option>
                  <option value={900}>每 15 分钟</option>
                </select>
              </div>
              <SettingToggle
                label="开机自动启动（托盘后台常驻）"
                checked={dashboard.settings.autostart}
                onChange={(v) => void updateSettings({ autostart: v })}
              />
              <SettingToggle
                label="低额度 Windows 通知提醒"
                checked={dashboard.settings.notify_low_quota}
                onChange={(v) => void updateSettings({ notify_low_quota: v })}
              />
              <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 10 }}>
                <label style={{ display: 'flex', flexDirection: 'column', gap: 4, fontSize: 12 }}>
                  预警阈值 (%)
                  <input
                    className="qg-input tabular-nums"
                    type="number"
                    min={5}
                    max={60}
                    value={dashboard.settings.low_quota_warning_pct}
                    onChange={(e) =>
                      void updateSettings({ low_quota_warning_pct: Number(e.target.value) })
                    }
                  />
                </label>
                <label style={{ display: 'flex', flexDirection: 'column', gap: 4, fontSize: 12 }}>
                  危急阈值 (%)
                  <input
                    className="qg-input tabular-nums"
                    type="number"
                    min={1}
                    max={25}
                    value={dashboard.settings.low_quota_critical_pct}
                    onChange={(e) =>
                      void updateSettings({ low_quota_critical_pct: Number(e.target.value) })
                    }
                  />
                </label>
              </div>
              <SettingToggle
                label="额度重置恢复通知"
                checked={dashboard.settings.notify_reset}
                onChange={(v) => void updateSettings({ notify_reset: v })}
              />
            </Glass>
          )}

          {tab === 'about' && (
            <Glass variant="regular" style={{ borderRadius: 22, padding: 20, display: 'flex', flexDirection: 'column', gap: 12 }}>
              <h2 style={{ fontSize: 16.5, fontWeight: 660, margin: 0 }}>关于 QuotaGlass v0.2.0</h2>
              <p style={{ fontSize: 12.5, color: 'var(--text-secondary)', margin: 0, lineHeight: 1.6 }}>
                Windows 11 原生 <strong>Liquid Glass Dynamic Island</strong> 多 AI 额度监控悬浮组件，基于 Tauri 2 + Rust + React 19 + Glisse + Motion 构建，MIT 开源许可。支持 1 到任意数量的账号并行监控，零明文凭证存储。
              </p>
              <div style={{ fontSize: 12.5, color: 'var(--text-secondary)', lineHeight: 1.8 }}>
                <div style={{ fontWeight: 620, color: 'var(--text-primary)', marginBottom: 4 }}>复用与致谢（全部 MIT 兼容许可）</div>
                <div>• 0kzh/glisse — Apple iOS 26 / macOS Tahoe Liquid Glass React 组件库</div>
                <div>• SeptYagu/codex-usage-overlay — Windows 多屏停靠几何与 agy 运行参数</div>
                <div>• JoshuaWang2211/ai-quota-deck — OpenAI / Claude / Grok 客户端与 Browser Bridge 协议</div>
                <div>• steipete/CodexBar — Cloud Code / Antigravity / Copilot / DeepSeek 配额协议参考</div>
                <div>• akiiwa-games/usage-float — Codex OAuth Refresh 协议常量参考</div>
              </div>
            </Glass>
          )}
        </main>
      </div>
    </div>
  );
}

function SettingToggle({
  label,
  checked,
  onChange,
}: {
  label: string;
  checked: boolean;
  onChange: (value: boolean) => void;
}) {
  return (
    <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', fontSize: 12.5, gap: 12 }}>
      <span>{label}</span>
      <Switch aria-label={label} checked={checked} onCheckedChange={onChange} />
    </div>
  );
}
