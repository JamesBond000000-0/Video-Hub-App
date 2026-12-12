import { Injectable } from '@angular/core';

import { convertFileSrc, isTauri } from '@tauri-apps/api/core';
import * as path from 'path';

import { SourceFolderService } from '../statistics/source-folder.service';

import type { ImageElement } from '../../../../interfaces/final-object.interface';

type FolderType = 'thumbnails' | 'filmstrips' | 'clips' | 'previews';

@Injectable()
export class FilePathService {

  replaceMap: any = {
    ' ': '%20',
    '(': '%28',
    ')': '%29',
  };

  constructor(
    public sourceFolderService: SourceFolderService,
  ) { }

  /**
   * Build a runtime-appropriate URL for generated hub media.
   * Electron keeps using file:// URLs; Tauri uses its scoped asset protocol.
   * @param folderPath - path to where `vha-folder` is stored
   * @param hubName    - name of hub (to pick the correct `vha-folder` name)
   * @param subfolder  - whether `thumbnails`, `filmstrips`, or `clips`
   * @param hash       - file hash
   * @param video      - boolean -- if true then extension is `.mp4`
   */
  createFilePath(folderPath: string, hubName: string, subfolder: FolderType, hash: string, video?: boolean): string {
    const filePath = path.normalize(path.join(
      folderPath,
      'vha-' + hubName,
      subfolder,
      hash + (video ? '.mp4' : '.jpg')
    ));

    if (isTauri()) {
      return convertFileSrc(filePath);
    }

    return 'file://' + filePath.replace(/\\/g, '/')
      .replace(/[ \(\)]/g, (match) => { return this.replaceMap[match]; });
      //         ^^^^^ replace the ` ` (space) as well as parentheses `(` and `)` with URL encoding from the `replaceMap`
  }

  /**
   * Build the browser-friendly path to a face display crop
   * (faces/crops/<faceId>.jpg inside the hub folder)
   * @param folderPath - path to where `vha-folder` is stored
   * @param hubName    - name of hub (to pick the correct `vha-folder` name)
   * @param faceId     - face identifier from the face index
   */
  createFaceCropPath(folderPath: string, hubName: string, faceId: string): string {
    const filePath = path.normalize(path.join(
      folderPath,
      'vha-' + hubName,
      'faces',
      'crops',
      faceId + '.jpg'
    ));

    if (isTauri()) {
      return convertFileSrc(filePath);
    }

    return 'file://' + filePath.replace(/\\/g, '/')
      .replace(/[ \(\)]/g, (match) => { return this.replaceMap[match]; });
  }

  /**
   * Build the browser-friendly path to one aligned face crop
   * (faces/aligned/<faceId>.jpg — written for every kept face at scan
   * time, unlike the per-group display crops above).
   */
  createFaceAlignedPath(folderPath: string, hubName: string, faceId: string): string {
    const filePath = path.normalize(path.join(
      folderPath,
      'vha-' + hubName,
      'faces',
      'aligned',
      faceId + '.jpg'
    ));

    if (isTauri()) {
      return convertFileSrc(filePath);
    }

    return 'file://' + filePath.replace(/\\/g, '/')
      .replace(/[ \(\)]/g, (match) => { return this.replaceMap[match]; });
  }

  /**
   * Faces whose display crop turned out to be missing. Display crops exist
   * only for faces that were group representatives at scan time; a pinned
   * representative from another face has none, so templates fall back to
   * the aligned crop (which exists for every face). The fallback must live
   * in the [src] binding value: an imperative img.src write is overwritten
   * by the next change-detection cycle and the broken URL is re-requested.
   */
  private readonly failedFaceCrops = new Set<string>();

  /** Record a missing display crop; returns true only the first time. */
  markFaceCropFailed(faceId: string): boolean {
    if (this.failedFaceCrops.has(faceId)) {
      return false;
    }
    this.failedFaceCrops.add(faceId);
    return true;
  }

  /** Display crop URL, or the aligned-crop fallback for known-missing crops. */
  createFaceCropPathOrAligned(folderPath: string, hubName: string, faceId: string): string {
    if (this.failedFaceCrops.has(faceId)) {
      return this.createFaceAlignedPath(folderPath, hubName, faceId);
    }
    return this.createFaceCropPath(folderPath, hubName, faceId);
  }

  /**
   * return file name without extension
   * e.g. `video.mp4` => `video`
   */
  getFileNameWithoutExtension(fileName: string): string {
    return fileName.slice().substr(0, fileName.lastIndexOf('.'));
  }

  /**
   * return extension without file name
   * e.g. `video.mp4` => `.mp4`
   */
  getFileNameExtension(fileName: string): string {
    return fileName.slice().split('.').pop();
  }

  /**
   * Return full filesystem path to video file
   */
  getPathFromImageElement(item: ImageElement): string {
    return path.join(
      this.sourceFolderService.selectedSourceFolder[item.inputSource].path,
      item.partialPath,
      item.fileName
    );
  }

}
