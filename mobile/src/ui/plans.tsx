import { useCallback, useState } from 'react';
import { View } from 'react-native';
import { useFocusEffect } from 'expo-router';
import { fetchPlans, type PlanWorkspace } from '../relay/plans';
import { client, useApp, useRelay } from './provider';
import { useError } from './components';
import { green } from './kit';

/** How often an open Projects screen reads the agents' state. */
const POLL_MS = 5000;

/**
 * The desktop's projects. Reads the cache while the screen is open; `refresh`
 * asks the desktop to read the issues from the forge first.
 */
export function usePlans(workspaceId?: string) {
  const { connection } = useRelay();
  const fail = useError();
  const [list, setList] = useState<PlanWorkspace[] | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const supported = connection === 'online' && client.supports('plans.get');
  const load = useCallback(
    async (force: boolean) => {
      if (!supported) return;
      if (force) setRefreshing(true);
      try {
        setList(await fetchPlans(client, force, workspaceId));
      } catch (error) {
        if (force) fail(error);
      } finally {
        if (force) setRefreshing(false);
      }
    },
    [supported, workspaceId], // eslint-disable-line react-hooks/exhaustive-deps
  );
  useFocusEffect(
    useCallback(() => {
      void load(false);
      const timer = setInterval(() => void load(false), POLL_MS);
      return () => clearInterval(timer);
    }, [load]),
  );
  return { list, supported, refreshing, refresh: () => load(true), reload: () => load(false) };
}

/** A thin bar of closed issues. */
export function ProgressBar({ percent, color }: { percent: number; color?: string | null }) {
  const { colors } = useApp();
  return (
    <View style={{ flex: 1, height: 6, borderRadius: 6, backgroundColor: colors.bg, overflow: 'hidden' }}>
      <View style={{ height: 6, width: `${Math.min(100, Math.max(0, percent))}%`, backgroundColor: color ?? green }} />
    </View>
  );
}
