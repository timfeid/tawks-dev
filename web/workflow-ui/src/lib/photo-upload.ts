export type UploadedPhoto = {
  url: string;
  /** A short description of the picture for people who can't see it. */
  alt?: string;
  /** The words read out of the picture, when they were asked for. */
  text?: string;
};

export type PhotoUploader = (file: File, options?: { readText?: boolean }) => Promise<string | UploadedPhoto>;

let uploader: PhotoUploader | null = null;

/** Lets the host app store a photo a member picks in a form and return its address. */
export function setPhotoUploader(next: PhotoUploader | null) {
  uploader = next;
}

export function photoUploader(): PhotoUploader | null {
  return uploader;
}

export function uploadedPhoto(result: string | UploadedPhoto): UploadedPhoto {
  return typeof result === 'string' ? { url: result } : result;
}
