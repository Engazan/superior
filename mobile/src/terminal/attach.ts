/** Images for a prompt: pick, make smaller, and upload them to the desktop. */
import * as ImagePicker from 'expo-image-picker';
import { ImageManipulator, SaveFormat } from 'expo-image-manipulator';
import type { RelayClient } from '../relay/client';

/** Longest edge of an image sent to the desktop. */
const MAX_EDGE = 2048;
/** Base64 characters per `upload.put`; a multiple of 4, so each part decodes alone. */
export const PART_CHARS = 120_000;
/** Most images in one prompt (the desktop has the same limit). */
export const MAX_IMAGES = 5;

export interface Attachment {
  /** Local file, for the preview. */
  uri: string;
  /** JPEG data in base64. */
  base64: string;
}

/** Split base64 into parts that each decode alone. */
export function base64Parts(data: string, size = PART_CHARS): string[] {
  if (size % 4 !== 0) throw new Error('part size must be a multiple of 4');
  const parts: string[] = [];
  for (let i = 0; i < data.length; i += size) parts.push(data.slice(i, i + size));
  return parts.length ? parts : [''];
}

/** The new size for a longest edge of `MAX_EDGE`, or null when it is small enough. */
export function fitSize(width: number, height: number): { width: number } | { height: number } | null {
  if (Math.max(width, height) <= MAX_EDGE) return null;
  return width >= height ? { width: MAX_EDGE } : { height: MAX_EDGE };
}

/** Let the user pick images (or take a photo); `null` when cancelled. */
export async function pickImages(source: 'library' | 'camera', room: number): Promise<Attachment[] | null> {
  const options: ImagePicker.ImagePickerOptions = { mediaTypes: ['images'], quality: 1, allowsMultipleSelection: source === 'library', selectionLimit: room };
  if (source === 'camera') {
    const permission = await ImagePicker.requestCameraPermissionsAsync();
    if (!permission.granted) throw new Error('camera_denied');
  }
  const result = source === 'camera' ? await ImagePicker.launchCameraAsync(options) : await ImagePicker.launchImageLibraryAsync(options);
  if (result.canceled) return null;
  const out: Attachment[] = [];
  for (const asset of result.assets.slice(0, room)) {
    const context = ImageManipulator.manipulate(asset.uri);
    const size = fitSize(asset.width, asset.height);
    if (size) context.resize(size);
    const image = await context.renderAsync();
    const saved = await image.saveAsync({ format: SaveFormat.JPEG, compress: 0.8, base64: true });
    if (saved.base64) out.push({ uri: saved.uri, base64: saved.base64 });
  }
  return out;
}

/** Send one image in parts; returns its upload id for `terminal.submit`. */
export async function uploadImage(client: RelayClient, image: Attachment, id: string, onPart?: (done: number, all: number) => void): Promise<string> {
  const parts = base64Parts(image.base64);
  for (const [part, data] of parts.entries()) {
    await client.request('upload.put', { uploadId: id, part, last: part === parts.length - 1, mime: 'image/jpeg', data }, undefined, 30_000);
    onPart?.(part + 1, parts.length);
  }
  return id;
}
