import { useEffect, useState } from 'react';
import { Alert, Pressable, RefreshControl, ScrollView, Switch, View } from 'react-native';
import { Stack, useLocalSearchParams } from 'expo-router';
import * as WebBrowser from 'expo-web-browser';
import { Card, Label, useError } from '../../ui/components';
import { amber, ConnectionBar, green, Segmented } from '../../ui/kit';
import { client, useApp, useRelay } from '../../ui/provider';
import { fetchForge, type ForgeItem, type ForgeList } from '../../relay/forge';
import { fetchPlans } from '../../relay/plans';

const ago = (at: number | null) => {
  if (!at) return '';
  const minutes = Math.max(0, Math.round((Date.now() - at) / 60000));
  if (minutes < 60) return `${minutes} min`;
  if (minutes < 48 * 60) return `${Math.round(minutes / 60)} h`;
  return `${Math.round(minutes / 1440)} d`;
};

function Row({ item, onAdd }: { item: ForgeItem; onAdd?: () => void }) {
  const { colors, t } = useApp();
  const stateColor = item.state === 'open' ? green : item.state === 'merged' ? colors.accent : colors.muted;
  const pipeline = item.pipeline === 'passed' ? '✓' : item.pipeline === 'failed' ? '✗' : item.pipeline === 'running' ? '●' : '';
  return (
    <Pressable
      accessibilityRole="link"
      onPress={() => item.url && void WebBrowser.openBrowserAsync(item.url)}
      onLongPress={onAdd}
      style={({ pressed }) => ({ paddingVertical: 10, gap: 4, opacity: pressed ? 0.6 : 1 })}
    >
      <View style={{ flexDirection: 'row', alignItems: 'center', gap: 8 }}>
        <View style={{ width: 8, height: 8, borderRadius: 8, backgroundColor: stateColor }} />
        <Label muted style={{ fontSize: 12 }}>
          #{item.id} · {t(item.state === 'merged' ? 'done' : item.state === 'open' ? 'running' : 'ended')}
          {item.draft ? ' · draft' : ''}
        </Label>
        {pipeline !== '' && (
          <Label style={{ fontSize: 12, color: item.pipeline === 'failed' ? colors.danger : item.pipeline === 'running' ? amber : green }}>
            {pipeline}
          </Label>
        )}
        <View style={{ flex: 1 }} />
        <Label muted style={{ fontSize: 12 }}>{ago(item.updatedAt)}</Label>
      </View>
      <Label style={{ fontSize: 15 }} numberOfLines={2}>{item.title}</Label>
      <View style={{ flexDirection: 'row', flexWrap: 'wrap', gap: 6, alignItems: 'center' }}>
        {item.author !== '' && <Label muted style={{ fontSize: 12 }}>{item.author}</Label>}
        {item.comments ? <Label muted style={{ fontSize: 12 }}>💬 {item.comments}</Label> : null}
        {item.labels.map((l) => (
          <View key={l.name} style={{ paddingHorizontal: 7, paddingVertical: 1, borderRadius: 999, borderWidth: 1, borderColor: l.color ?? colors.border }}>
            <Label style={{ fontSize: 11, color: l.color ?? colors.muted }}>{l.name}</Label>
          </View>
        ))}
      </View>
    </Pressable>
  );
}

export default function Dashboard() {
  const { workspaceId, name } = useLocalSearchParams<{ workspaceId: string; name?: string }>();
  const { t, colors } = useApp();
  const { connection } = useRelay();
  const fail = useError();
  const [kind, setKind] = useState<'pr' | 'issue'>('pr');
  const [openOnly, setOpenOnly] = useState(true);
  const [mine, setMine] = useState(false);
  // Pull to refresh reads again with the same filters.
  const [tick, setTick] = useState(0);
  const key = `${workspaceId}|${kind}|${openOnly}|${mine}|${tick}`;
  // The last answer and the filters it is for: the old list stays while a new one loads.
  const [result, setResult] = useState<{ key: string; data: ForgeList | null } | null>(null);
  useEffect(() => {
    if (connection !== 'online') return;
    let active = true;
    fetchForge(client, workspaceId, kind, openOnly, mine)
      .then((data) => active && setResult({ key, data }))
      .catch((error) => {
        if (!active) return;
        setResult((old) => ({ key, data: old?.data ?? null }));
        fail(error);
      });
    return () => {
      active = false;
    };
  }, [key, connection]); // eslint-disable-line react-hooks/exhaustive-deps
  const data = result?.data ?? null;
  const loading = connection === 'online' && result?.key !== key;
  /** Add an issue to one of the workspace's projects. */
  const addToProject = async (item: ForgeItem) => {
    try {
      const plans = (await fetchPlans(client, false, workspaceId)).find((w) => w.workspaceId === workspaceId)?.projects ?? [];
      if (!plans.length) return Alert.alert('Superior', t('emptyPlans'));
      Alert.alert(`#${item.id}`, item.title, [
        ...plans.map((p) => ({
          text: p.name,
          onPress: () =>
            void client
              .mutate({ type: 'plans.issues.add', workspaceId, projectId: p.id, issueId: item.id, title: item.title, url: item.url })
              .then((op) => client.waitOperation(op))
              .catch(fail),
        })),
        { text: t('cancel'), style: 'cancel' as const },
      ]);
    } catch (error) {
      fail(error);
    }
  };
  const canAdd = kind === 'issue' && client.supports('plans.issues.add');
  return (
    <ScrollView
      style={{ flex: 1, backgroundColor: colors.bg }}
      contentContainerStyle={{ padding: 16, gap: 12, paddingBottom: 40 }}
      refreshControl={<RefreshControl refreshing={loading} onRefresh={() => setTick(tick + 1)} />}
    >
      <Stack.Screen options={{ title: data?.repo ?? name ?? t('dashboard') }} />
      {connection !== 'online' && <ConnectionBar />}
      <Segmented<'pr' | 'issue'>
        value={kind}
        onChange={setKind}
        options={[
          { value: 'pr', label: 'PR', symbol: { ios: 'arrow.triangle.pull', android: 'merge' } },
          { value: 'issue', label: 'Issues', symbol: { ios: 'smallcircle.filled.circle', android: 'adjust' } },
        ]}
      />
      <Card style={{ paddingHorizontal: 14, paddingVertical: 4 }}>
        <View style={{ flexDirection: 'row', alignItems: 'center', paddingVertical: 6 }}>
          <Label style={{ flex: 1 }}>{t('openOnly')}</Label>
          <Switch value={openOnly} onValueChange={setOpenOnly} />
        </View>
        <View style={{ flexDirection: 'row', alignItems: 'center', paddingVertical: 6, borderTopWidth: 1, borderColor: colors.border }}>
          <Label style={{ flex: 1 }}>{t('mine')}</Label>
          <Switch value={mine} onValueChange={setMine} />
        </View>
      </Card>
      {data && (
        <Card style={{ paddingHorizontal: 14, paddingVertical: 2 }}>
          {data.items.map((item, i) => (
            <View key={item.id} style={{ borderTopWidth: i ? 1 : 0, borderColor: colors.border }}>
              <Row item={item} onAdd={canAdd ? () => void addToProject(item) : undefined} />
            </View>
          ))}
          {!data.items.length && <Label muted style={{ paddingVertical: 12 }}>—</Label>}
        </Card>
      )}
      {canAdd && data && data.items.length > 0 && (
        <Label muted style={{ fontSize: 12, textAlign: 'center' }}>{t('addToProjectHint')}</Label>
      )}
    </ScrollView>
  );
}
