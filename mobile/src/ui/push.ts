/** Push notifications: the token for the relay, and opening a tapped one. */
import { useEffect } from 'react';
import { Platform } from 'react-native';
import Constants from 'expo-constants';
import * as Notifications from 'expo-notifications';
import { router } from 'expo-router';
import { client, useApp } from './provider';

// The relay sends no push to an open app; show one anyway if it comes.
Notifications.setNotificationHandler({
  handleNotification: async () => ({ shouldShowBanner: true, shouldShowList: true, shouldPlaySound: false, shouldSetBadge: false }),
});

/** Ask for permission and read this phone's Expo push token. */
export async function pushToken(ask: boolean): Promise<string> {
  const current = await Notifications.getPermissionsAsync();
  const granted = current.granted || (ask && (await Notifications.requestPermissionsAsync()).granted);
  if (!granted) throw new Error('notifications_denied');
  if (Platform.OS === 'android')
    // eslint-disable-next-line import/namespace -- the enum comes through `export *`, which the lint rule cannot follow
    await Notifications.setNotificationChannelAsync('agents', { name: 'Agents', importance: Notifications.AndroidImportance.HIGH });
  const projectId = (Constants.expoConfig?.extra as { eas?: { projectId?: string } } | undefined)?.eas?.projectId;
  return (await Notifications.getExpoPushTokenAsync({ projectId })).data;
}

/** Where a tapped push leads: its desktop and terminal. */
export function pushTarget(data: unknown): { hostId: string; sessionId: string } | null {
  const d = data as Record<string, unknown> | null;
  const id = /^[0-9a-f-]{36}$/i;
  return d && typeof d.hostId === 'string' && id.test(d.hostId) && typeof d.sessionId === 'string' && id.test(d.sessionId)
    ? { hostId: d.hostId, sessionId: d.sessionId }
    : null;
}

/** Keep the relay's token in step with the setting; open tapped pushes. */
export function usePush() {
  const { preferences, language, hosts, loaded, selected, select } = useApp();
  const enabled = preferences.notifications;
  useEffect(() => {
    if (Platform.OS === 'web') return;
    if (!enabled) {
      client.setPush(null, language);
      return;
    }
    void pushToken(false)
      .then((token) => client.setPush(token, language))
      .catch(() => client.setPush(null, language));
  }, [enabled, language, selected?.id]);
  useEffect(() => {
    // Wait for the saved desktops: a push names one of them.
    if (Platform.OS === 'web' || !loaded) return;
    const open = (response: Notifications.NotificationResponse | null) => {
      const target = pushTarget(response?.notification.request.content.data);
      if (!target) return;
      const host = hosts.find((h) => h.pairing.hostId === target.hostId);
      void (async () => {
        if (host && host.id !== selected?.id) await select(host);
        router.push({ pathname: '/terminal/[id]', params: { id: target.sessionId } });
      })();
    };
    void Notifications.getLastNotificationResponseAsync().then((r) => {
      if (r) {
        open(r);
        void Notifications.clearLastNotificationResponseAsync();
      }
    });
    const sub = Notifications.addNotificationResponseReceivedListener(open);
    return () => sub.remove();
  }, [loaded, hosts, selected?.id]); // eslint-disable-line react-hooks/exhaustive-deps
}
