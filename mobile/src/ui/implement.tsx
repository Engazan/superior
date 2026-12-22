import { useEffect, useState } from 'react';
import { ActivityIndicator, Pressable, ScrollView, Switch, Text, View } from 'react-native';
import { router } from 'expo-router';
import { fetchRoles, type AgentAccount, type AgentRoleInfo } from '../relay/plans';
import { client, useApp } from './provider';
import { Label, SolidButton, useError } from './components';

/** Roles and accounts change rarely: read them once per app run. */
let cached: { roles: AgentRoleInfo[]; accounts: AgentAccount[] } | null = null;

function Chip({ label, active, onPress }: { label: string; active: boolean; onPress(): void }) {
  const { colors } = useApp();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityState={{ selected: active }}
      onPress={onPress}
      style={({ pressed }) => ({
        paddingHorizontal: 12,
        paddingVertical: 7,
        borderRadius: 999,
        borderWidth: 1,
        borderColor: active ? colors.accent : colors.border,
        backgroundColor: active ? colors.accent : colors.card,
        opacity: pressed ? 0.7 : 1,
      })}
    >
      <Text style={{ color: active ? colors.onAccent : colors.text, fontSize: 14, fontWeight: '600' }}>{label}</Text>
    </Pressable>
  );
}

function Chips({ children }: { children: React.ReactNode }) {
  return (
    <ScrollView horizontal showsHorizontalScrollIndicator={false} contentContainerStyle={{ gap: 6 }}>
      {children}
    </ScrollView>
  );
}

/**
 * Start an agent on an issue: role, account and place. When the desktop
 * has started it, the phone opens its terminal.
 */
export function ImplementPanel({
  workspaceId,
  projectId,
  issueId,
  onDone,
}: {
  workspaceId: string;
  projectId: string;
  issueId: number;
  onDone(): void;
}) {
  const { t, colors } = useApp();
  const fail = useError();
  const [data, setData] = useState(cached);
  const [role, setRole] = useState<string | null>(null);
  const [account, setAccount] = useState<string | null>(null);
  const [worktree, setWorktree] = useState(false);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (data) return;
    void fetchRoles(client)
      .then((loaded) => {
        cached = loaded;
        setData(loaded);
      })
      .catch(fail);
  }, []); // eslint-disable-line react-hooks/exhaustive-deps
  const roles = data
    ? [...data.roles].sort((a, b) => Number(b.id === 'orchestrator') - Number(a.id === 'orchestrator'))
    : [];
  const chosen = role ?? roles[0]?.id ?? null;
  const start = async () => {
    if (!chosen) return;
    setBusy(true);
    try {
      const started = await client.mutate({
        type: 'issues.implement',
        workspaceId,
        projectId,
        issueId,
        roleId: chosen,
        ...(account ? { profileId: account } : {}),
        worktree,
      });
      const done = await client.waitOperation(started);
      const sessionId = done.result?.sessionId;
      onDone();
      await client.refresh();
      if (sessionId) router.push({ pathname: '/terminal/[id]', params: { id: sessionId } });
    } catch (error) {
      fail(error);
    } finally {
      setBusy(false);
    }
  };
  if (!data) return <ActivityIndicator style={{ padding: 12 }} color={colors.muted} />;
  return (
    <View style={{ gap: 10, paddingTop: 6, paddingBottom: 4 }}>
      <Label muted style={{ fontSize: 12 }}>{t('role')}</Label>
      <Chips>
        {roles.map((r) => (
          <Chip key={r.id} label={r.name} active={r.id === chosen} onPress={() => setRole(r.id)} />
        ))}
      </Chips>
      <Label muted style={{ fontSize: 12 }}>{t('account')}</Label>
      <Chips>
        <Chip label={t('roleDefault')} active={account === null} onPress={() => setAccount(null)} />
        {data.accounts.map((a) => (
          <Chip key={a.id} label={a.name} active={a.id === account} onPress={() => setAccount(a.id)} />
        ))}
      </Chips>
      <View style={{ flexDirection: 'row', alignItems: 'center' }}>
        <Label style={{ flex: 1 }}>{t('ownWorktree')}</Label>
        <Switch value={worktree} onValueChange={setWorktree} />
      </View>
      {busy ? (
        <View style={{ flexDirection: 'row', alignItems: 'center', gap: 10, padding: 12 }}>
          <ActivityIndicator color={colors.accent} />
          <Label muted>{t('agentStarted')}</Label>
        </View>
      ) : (
        <SolidButton title={t('start')} symbol={{ ios: 'play.fill', android: 'play_arrow' }} disabled={!chosen} onPress={() => void start()} />
      )}
    </View>
  );
}
