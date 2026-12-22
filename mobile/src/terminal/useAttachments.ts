import { useState } from 'react';
import { ActionSheetIOS, Alert, Platform } from 'react-native';
import * as Crypto from 'expo-crypto';
import { client, useApp } from '../ui/provider';
import { MAX_IMAGES, pickImages, uploadImage, type Attachment } from './attach';

/** Images waiting to go with the next prompt. */
export function useAttachments(fail: (error: unknown) => void) {
  const { t } = useApp();
  const [items, setItems] = useState<Attachment[]>([]);
  const [status, setStatus] = useState('');
  const supported = client.supports('upload.put');
  const pick = (source: 'library' | 'camera') =>
    void pickImages(source, MAX_IMAGES - items.length)
      .then((picked) => picked && setItems((old) => [...old, ...picked].slice(0, MAX_IMAGES)))
      .catch(fail);
  const add = () => {
    if (items.length >= MAX_IMAGES) return;
    const labels = [t('photoLibrary'), t('camera'), t('cancel')];
    if (Platform.OS === 'ios')
      ActionSheetIOS.showActionSheetWithOptions({ options: labels, cancelButtonIndex: 2 }, (i) => {
        if (i === 0) pick('library');
        if (i === 1) pick('camera');
      });
    else
      Alert.alert(t('attachImage'), undefined, [
        { text: labels[0], onPress: () => pick('library') },
        { text: labels[1], onPress: () => pick('camera') },
        { text: labels[2], style: 'cancel' },
      ]);
  };
  /** Upload every image; returns the ids for `terminal.submit`. */
  const upload = async (): Promise<string[]> => {
    const ids: string[] = [];
    try {
      for (const [i, item] of items.entries()) {
        ids.push(
          await uploadImage(client, item, Crypto.randomUUID(), (done, all) =>
            setStatus(`${t('uploading')} ${i + 1}/${items.length} · ${Math.round((done / all) * 100)} %`),
          ),
        );
      }
      return ids;
    } finally {
      setStatus('');
    }
  };
  return {
    items,
    status,
    supported,
    add,
    remove: (index: number) => setItems((old) => old.filter((_, i) => i !== index)),
    upload,
    clear: () => setItems([]),
  };
}
