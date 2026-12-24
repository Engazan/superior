import { useState } from 'react';
import { Alert, Pressable, RefreshControl, ScrollView, View } from 'react-native';
import { router, Stack, useLocalSearchParams } from 'expo-router';
import * as WebBrowser from 'expo-web-browser';
import { SymbolView } from 'expo-symbols';
import { Card, Label, useError } from '../../ui/components';
import { amber, ConnectionBar, green, TextLink } from '../../ui/kit';
import { ProgressBar, usePlans } from '../../ui/plans';
import { ImplementPanel } from '../../ui/implement';
import { client, useApp, useRelay } from '../../ui/provider';
import { percent, type PlanAgent, type PlanIssue } from '../../relay/plans';
import type { MobileMutation } from '@shared/mobileRelay';

function AgentChip({ agent }: { agent: PlanAgent }) {
  const { t, colors } = useApp();
  const color = agent.state === 'working' ? green : agent.state === 'waiting' ? amber : colors.muted;
  return (
    <Pressable
      accessibilityRole="button"
      onPress={() => router.push({ pathname: '/terminal/[id]', params: { id: agent.sessionId } })}
      hitSlop={6}
      style={({ pressed }) => ({
        flexDirection: 'row',
        alignItems: 'center',
        gap: 6,
        paddingHorizontal: 10,
        paddingVertical: 5,
        borderRadius: 999,
        borderWidth: 1,
        borderColor: color,
        opacity: pressed ? 0.6 : 1,
      })}
    >
      <View style={{ width: 7, height: 7, borderRadius: 7, backgroundColor: color }} />
      <Label style={{ fontSize: 13, color }}>{t(agent.state)}</Label>
    </Pressable>
  );
}

export default function PlanScreen() {
  const { id, workspaceId, name } = useLocalSearchParams<{ id: string; workspaceId: string; name?: string }>();
  const { t, colors } = useApp();
  const { connection } = useRelay();
  const fail = useError();
  const { list, refreshing, refresh, reload } = usePlans(workspaceId);
  const [open, setOpen] = useState<number | null>(null);
  const plan = list?.find((w) => w.workspaceId === workspaceId)?.projects.find((p) => p.id === id);
  const canImplement = client.supports('issues.implement');
  const edit = async (action: MobileMutation) => {
    try {
      await client.waitOperation(await client.mutate(action));
      await reload();
    } catch (error) {
      fail(error);
    }
  };
  const menu = (issue: PlanIssue, index: number) => {
    const issues = plan?.issues ?? [];
    const base = { workspaceId, projectId: id, issueId: issue.id };
    const buttons: Parameters<typeof Alert.alert>[2] = [];
    if (issue.url) buttons.push({ text: t('openIssue'), onPress: () => void WebBrowser.openBrowserAsync(issue.url) });
    if (client.supports('plans.issues.move')) {
      if (index > 0) buttons.push({ text: t('moveUp'), onPress: () => void edit({ type: 'plans.issues.move', ...base, onto: issues[index - 1].id }) });
      if (index < issues.length - 1)
        buttons.push({ text: t('moveDown'), onPress: () => void edit({ type: 'plans.issues.move', ...base, onto: issues[index + 1].id }) });
    }
    if (client.supports('plans.issues.remove'))
      buttons.push({ text: t('remove'), style: 'destructive', onPress: () => void edit({ type: 'plans.issues.remove', ...base }) });
    buttons.push({ text: t('cancel'), style: 'cancel' });
    Alert.alert(`#${issue.id}`, issue.title, buttons);
  };
  return (
    <ScrollView
      style={{ flex: 1, backgroundColor: colors.bg }}
      contentContainerStyle={{ padding: 16, gap: 12, paddingBottom: 40 }}
      keyboardShouldPersistTaps="handled"
      refreshControl={<RefreshControl refreshing={refreshing} onRefresh={() => void refresh()} />}
    >
      <Stack.Screen options={{ title: plan?.name ?? name ?? t('projects') }} />
      {connection !== 'online' && <ConnectionBar />}
      {plan && (
        <Card style={{ padding: 14, gap: 8 }}>
          <View style={{ flexDirection: 'row', alignItems: 'baseline' }}>
            <Label style={{ flex: 1, fontSize: 28, lineHeight: 34, fontWeight: '700' }}>{percent(plan)} %</Label>
            <Label muted>
              {plan.closed}/{plan.total}
            </Label>
          </View>
          <View style={{ flexDirection: 'row' }}>
            <ProgressBar percent={percent(plan)} color={plan.color} />
          </View>
        </Card>
      )}
      {plan && (
        <Card style={{ paddingHorizontal: 14, paddingVertical: 2 }}>
          {plan.issues.map((issue, index) => (
            <View key={issue.id} style={{ borderTopWidth: index ? 1 : 0, borderColor: colors.border, paddingVertical: 10, gap: 6 }}>
              <Pressable
                accessibilityRole="button"
                onPress={() => menu(issue, index)}
                onLongPress={() => menu(issue, index)}
                style={({ pressed }) => ({ flexDirection: 'row', alignItems: 'center', gap: 10, opacity: pressed ? 0.6 : 1 })}
              >
                <SymbolView
                  name={issue.closed ? { ios: 'checkmark.circle.fill', android: 'check_circle' } : { ios: 'circle', android: 'radio_button_unchecked' }}
                  size={20}
                  tintColor={issue.closed ? green : colors.muted}
                  fallback={<Label>{issue.closed ? '✓' : '○'}</Label>}
                />
                <View style={{ flex: 1 }}>
                  <Label muted style={{ fontSize: 12 }}>#{issue.id}</Label>
                  <Label
                    style={{ fontSize: 15, color: issue.closed ? colors.muted : colors.text, textDecorationLine: issue.closed ? 'line-through' : 'none' }}
                    numberOfLines={2}
                  >
                    {issue.title || `#${issue.id}`}
                  </Label>
                </View>
              </Pressable>
              <View style={{ flexDirection: 'row', alignItems: 'center', gap: 8, paddingLeft: 30 }}>
                {issue.agent && <AgentChip agent={issue.agent} />}
                {!issue.closed && canImplement && (
                  <TextLink
                    accent
                    title={t('implement')}
                    symbol={{ ios: 'sparkles', android: 'auto_awesome' }}
                    onPress={() => setOpen(open === issue.id ? null : issue.id)}
                  />
                )}
              </View>
              {open === issue.id && (
                <View style={{ paddingLeft: 30 }}>
                  <ImplementPanel workspaceId={workspaceId} projectId={id} issueId={issue.id} onDone={() => setOpen(null)} />
                </View>
              )}
            </View>
          ))}
          {!plan.issues.length && (
            <Label muted style={{ paddingVertical: 12 }}>
              {t('emptyIssues')}
            </Label>
          )}
        </Card>
      )}
    </ScrollView>
  );
}
