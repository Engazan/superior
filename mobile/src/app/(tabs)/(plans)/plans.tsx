import { Pressable, RefreshControl, ScrollView, View } from 'react-native';
import { router } from 'expo-router';
import { Card, Label, SectionTitle } from '../../../ui/components';
import { Chevron, ConnectionBar, Dot } from '../../../ui/kit';
import { ProgressBar, usePlans } from '../../../ui/plans';
import { useApp, useRelay } from '../../../ui/provider';
import { percent, type Plan, type PlanWorkspace } from '../../../relay/plans';

function PlanRow({ workspace, plan }: { workspace: PlanWorkspace; plan: Plan }) {
  const { colors } = useApp();
  const working = plan.issues.filter((i) => i.agent?.state === 'working').length;
  const waiting = plan.issues.filter((i) => i.agent?.state === 'waiting').length;
  return (
    <Pressable
      accessibilityRole="button"
      onPress={() => router.push({ pathname: '/plan/[id]', params: { id: plan.id, workspaceId: workspace.workspaceId, name: plan.name } })}
      style={({ pressed }) => ({ gap: 8, paddingVertical: 12, opacity: pressed ? 0.6 : 1 })}
    >
      <View style={{ flexDirection: 'row', alignItems: 'center', gap: 10 }}>
        {plan.color && <Dot color={plan.color} />}
        <Label style={{ flex: 1, fontSize: 16, fontWeight: '600' }} numberOfLines={1}>
          {plan.name}
        </Label>
        <Label muted style={{ fontSize: 13 }}>
          {plan.closed}/{plan.total} · {percent(plan)} %
        </Label>
        <Chevron />
      </View>
      <View style={{ flexDirection: 'row' }}>
        <ProgressBar percent={percent(plan)} color={plan.color} />
      </View>
      {(working > 0 || waiting > 0) && (
        <Label muted style={{ fontSize: 12, color: waiting ? colors.accent : colors.muted }}>
          {[working && `⚙︎ ${working}`, waiting && `⏸ ${waiting}`].filter(Boolean).join('  ')}
        </Label>
      )}
    </Pressable>
  );
}

export default function Plans() {
  const { t, colors } = useApp();
  const { connection, capabilities } = useRelay();
  const { list, supported, refreshing, refresh } = usePlans();
  const withPlans = (list ?? []).filter((w) => w.projects.length > 0);
  return (
    <ScrollView
      contentInsetAdjustmentBehavior="automatic"
      style={{ flex: 1, backgroundColor: colors.bg }}
      contentContainerStyle={{ padding: 16, gap: 12, paddingBottom: 40 }}
      refreshControl={<RefreshControl refreshing={refreshing} onRefresh={() => void refresh()} />}
    >
      {connection !== 'online' && <ConnectionBar />}
      {connection === 'online' && capabilities && !supported && (
        <Card>
          <Label muted>{t('updateDesktop')}</Label>
        </Card>
      )}
      {withPlans.map((w) => (
        <View key={w.workspaceId} style={{ gap: 6 }}>
          <SectionTitle>{w.name}</SectionTitle>
          <Card style={{ paddingHorizontal: 14, paddingVertical: 2 }}>
            {w.projects.map((p, i) => (
              <View key={p.id} style={{ borderTopWidth: i ? 1 : 0, borderColor: colors.border }}>
                <PlanRow workspace={w} plan={p} />
              </View>
            ))}
            {!w.linked && (
              <Label muted style={{ fontSize: 12, paddingBottom: 10 }}>
                {t('notLinked')}
              </Label>
            )}
          </Card>
        </View>
      ))}
      {supported && list !== null && !withPlans.length && (
        <Card>
          <Label muted>{t('emptyPlans')}</Label>
        </Card>
      )}
    </ScrollView>
  );
}
