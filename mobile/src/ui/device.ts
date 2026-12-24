/** What this phone tells the desktop about itself: its name, model and system. */
import { Platform } from 'react-native';
import * as Device from 'expo-device';
import type { DeviceInfo } from '../relay/client';

export function deviceInfo(): DeviceInfo {
  const system = Device.osName ?? (Platform.OS === 'ios' ? 'iOS' : Platform.OS === 'android' ? 'Android' : Platform.OS);
  const version = Device.osVersion ?? String(Platform.Version ?? '');
  return {
    name: Device.deviceName ?? undefined,
    model: Device.modelName ?? undefined,
    os: `${system} ${version}`.trim(),
  };
}
