import { ApplicationRef, Injectable } from '@angular/core';

import { ImageElementService } from './image-element.service';

import type { FaceSettings, ImageElement } from '../../../interfaces/final-object.interface';
import type { FaceIndexFile, FaceIndexPayload, FaceModelStatus, FaceStats, PersonRecord } from '../../../node/face/face-types';

// Angular-side defaults for FaceSettings ( mirror of node/main-globals.ts;
// kept in sync with the design doc §7 )
export const DEFAULT_FACE_SETTINGS: FaceSettings = {
  enabled: false,
  modelPack: 'quality',
  maxFramesPerVideo: 60,
  sampleIntervalSec: 30,
  minFaceSizePx: 40,
  clusterThreshold: 0.5,
  autoScanNew: true,
  attributesEnabled: false,
  attributeSamplesPerGroup: 5,
  provider: 'auto',
};

export interface FaceGroupForDisplay {
  groupId: number;
  representativeFaceId: string; // file name stem of the display crop in faces/crops/
  times: number[];              // appearance times (seconds), ascending
  personId: string;             // person this group was clustered into ('' when unclustered)
}

/** One detected face of a person, as returned by face-get-person-faces. */
export interface PersonFaceInfo {
  faceId: string;
  videoHash: string;
  t: number;
  groupId: number;
  representative: boolean;
  excluded?: boolean; // marked as a false detection by the user
}

/** One (video, within-video group) as used by the manual edit UI (Phase 3). */
export interface PersonGroupInfo {
  key: string;                  // "<videoHash>#<groupId>" -- the pin/edit unit
  videoHash: string;
  groupId: number;
  representativeFaceId: string; // group representative (has a display crop)
  faceCount: number;
  times: number[];              // appearance times (seconds), ascending
  personId: string;             // owning person ('' when unassigned)
}

/**
 * Renderer-side window onto face recognition (design doc §9.1):
 * holds the model placement status and the face index received from the
 * main process, and sends face requests back over IPC.
 */
/** Progress of a one-click model download (Tauri backend emits these). */
export interface FaceDownloadProgress {
  pack: string;
  stage: 'downloading' | 'extracting' | 'done' | 'error' | 'cancelled';
  received: number;   // bytes received of the current file
  total: number;      // bytes total of the current file (0 when unknown)
  message: string;    // error detail when stage is 'error'
}

@Injectable({ providedIn: 'root' })
export class FaceService {

  modelStatus: FaceModelStatus = null;
  downloadProgress: FaceDownloadProgress = null;
  faceIndex: FaceIndexFile = null;
  modelMismatch = false;
  stats: FaceStats = { scannedVideos: 0, videosWithFaces: 0, totalFaces: 0, totalGroups: 0, totalPersons: 0 };
  personsByVideo: Record<string, string[]> = {};
  personsVersion = 0; // bumped on every index receipt; used as a pipe trigger

  // Derived caches rebuilt once per index receipt (rebuildDerivedCache):
  // template bindings read these O(1) maps instead of re-scanning every
  // face on each change-detection cycle.
  private personByIdMap = new Map<string, PersonRecord>();
  private groupsByPersonMap = new Map<string, PersonGroupInfo[]>();
  private faceGroupsByVideoMap = new Map<string, FaceGroupForDisplay[]>();
  private sortedSidebarPersons: PersonRecord[] = [];
  private earliestByPersonMap = new Map<string, number>();
  private displayCropFaceIds = new Set<string>();
  private personFacesCache = new Map<string, PersonFaceInfo[]>();

  private initialized = false;

  constructor(
    private imageElementService: ImageElementService,
    private appRef: ApplicationRef
  ) { }

  /** All clustered persons (empty until the first re-clustering). */
  get persons(): PersonRecord[] {
    return (this.faceIndex && this.faceIndex.persons) || [];
  }

  personById(personId: string): PersonRecord {
    return this.personByIdMap.get(personId);
  }

  /** Numeric part of a person ID, for the "Person N" fallback label. */
  personNumber(person: PersonRecord): number {
    const n = parseInt(person.personId.substring(1), 10);
    return isNaN(n) ? 0 : n;
  }

  /** Sidebar order (§8.1): most videos first; hidden persons excluded. */
  sidebarPersons(limit: number): PersonRecord[] {
    return this.sortedSidebarPersons.slice(0, limit);
  }

  initialize(): void {
    if (this.initialized) {
      return;
    }
    this.initialized = true;

    (window as any).myElectron.receiveFromMain('face-model-status-returning', (status: FaceModelStatus) => {
      this.modelStatus = status;
    });

    (window as any).myElectron.receiveFromMain('face-download-progress', (progress: FaceDownloadProgress) => {
      this.downloadProgress = progress;
      if (progress && (progress.stage === 'done' || progress.stage === 'error' || progress.stage === 'cancelled')) {
        // Terminal stages stay visible until the next status refresh;
        // clear the in-progress state a little later so the user can
        // see the outcome.
        setTimeout(() => {
          if (this.downloadProgress === progress) {
            this.downloadProgress = null;
            this.appRef.tick(); // SPIKE (zoneless): timer callbacks do not schedule CD
          }
        }, 6000);
      }
    });

    (window as any).myElectron.receiveFromMain('face-index-returning', (payload: FaceIndexPayload) => {
      this.faceIndex = payload ? payload.index : null;
      this.modelMismatch = payload ? payload.modelMismatch : false;
      if (payload && payload.stats) {
        this.stats = payload.stats;
      }
      if (payload && payload.personsByVideo) {
        this.personsByVideo = payload.personsByVideo;
      } else if (this.modelMismatch) {
        this.personsByVideo = {};
      } else {
        // Slim payload: rebuild video -> person IDs from the persons'
        // own videoHashes (same content the backend map carried).
        const derived: Record<string, string[]> = {};
        this.persons.forEach((person) => {
          (person.videoHashes || []).forEach((hash) => {
            (derived[hash] = derived[hash] || []).push(person.personId);
          });
        });
        this.personsByVideo = derived;
      }
      this.personsVersion++;
      this.rebuildDerivedCache();
      this.applyPersonsCache();
    });

    (window as any).myElectron.receiveFromMain('face-index-updated', () => {
      this.requestIndex();
    });

    (window as any).myElectron.receiveFromMain('face-person-faces-returning', (personId: string, faces: PersonFaceInfo[]) => {
      this.personFacesCache.set(personId, faces || []);
    });
  }

  /**
   * Write the index-derived person IDs into the in-memory image elements
   * (the .vha2 `persons` cache, §6.5). The index is the source of truth:
   * videos absent from it lose their cached IDs (e.g. after the faces
   * folder was deleted). Marks the hub dirty when anything changed; the
   * file itself is written by the app's normal save flow.
   */
  applyPersonsCache(): void {
    let changed = false;
    this.imageElementService.imageElements.forEach((element, index) => {
      const next: string[] = this.personsByVideo[element.hash] || [];
      const current: string[] = element.persons || [];
      const same = next.length === current.length && next.every((id, i) => id === current[i]);
      if (!same) {
        this.imageElementService.replaceElementAt(index, {
          ...element,
          persons: next.length > 0 ? [...next] : undefined
        }, false);
        changed = true;
      }
    });
    if (changed) {
      this.imageElementService.refreshArrayRef();
      this.imageElementService.finalArrayNeedsSaving = true;
    }
  }

  requestModelStatus(): void {
    (window as any).myElectron.sendToMain('face-get-model-status');
  }

  requestIndex(): void {
    (window as any).myElectron.sendToMain('face-get-index');
  }

  /** Fetch every detected face of one person (detected-faces viewer). */
  requestPersonFaces(personId: string): void {
    (window as any).myElectron.sendToMain('face-get-person-faces', personId);
  }

  /** Cached faces of one person (undefined until the reply arrives). */
  personFaces(personId: string): PersonFaceInfo[] {
    return this.personFacesCache.get(personId);
  }

  /** Mark a face as a false detection (or restore it). */
  setFaceExcluded(faceId: string, excluded: boolean): void {
    (window as any).myElectron.sendToMain('face-set-face-excluded', faceId, excluded);
  }

  requestScanAll(imageElements: ImageElement[]): void {
    (window as any).myElectron.sendToMain('face-scan-request', imageElements);
  }

  requestRecluster(imageElements: ImageElement[]): void {
    (window as any).myElectron.sendToMain('face-recluster', imageElements);
  }

  requestAttributes(imageElements: ImageElement[]): void {
    (window as any).myElectron.sendToMain('face-attributes-request', imageElements);
  }

  renamePerson(personId: string, name: string): void {
    (window as any).myElectron.sendToMain('face-rename-person', personId, name);
  }

  setPersonHidden(personId: string, hidden: boolean): void {
    (window as any).myElectron.sendToMain('face-set-person-hidden', personId, hidden);
  }

  /** Merge 2+ persons into one (Phase 3; the survivor rule lives in main). */
  mergePersons(personIds: string[]): void {
    (window as any).myElectron.sendToMain('face-merge-persons', personIds);
  }

  /** Split the listed groups of a person off into a new person (Phase 3). */
  splitPerson(personId: string, groupKeys: string[]): void {
    (window as any).myElectron.sendToMain('face-split-person', personId, groupKeys);
  }

  /** Move groups to another person, or to unassigned when null (Phase 3). */
  moveGroups(groupKeys: string[], targetPersonId: string | null): void {
    (window as any).myElectron.sendToMain('face-move-groups', groupKeys, targetPersonId);
  }

  /** Pin a person's representative face (Phase 3). */
  setPersonRepresentative(personId: string, faceId: string): void {
    (window as any).myElectron.sendToMain('face-set-person-representative', personId, faceId);
  }

  /**
   * Rebuild every derived view from the just-received index, once.
   * Supports both payload shapes: Electron's full face records and
   * Tauri's slim per-group summaries. Afterwards `groupsOfPerson`,
   * `faceGroupsForVideo`, `personById` and `sidebarPersons` are map
   * lookups, so change detection never re-scans the index.
   */
  private rebuildDerivedCache(): void {
    this.personFacesCache.clear();
    this.personByIdMap = new Map(this.persons.map((p) => [p.personId, p]));
    this.sortedSidebarPersons = this.persons
      .filter((p) => !p.hidden)
      .sort((a, b) => (b.videoHashes.length - a.videoHashes.length) || (b.faceCount - a.faceCount));

    const groupsByPerson = new Map<string, PersonGroupInfo[]>();
    const groupsByVideo = new Map<string, FaceGroupForDisplay[]>();
    const displayCrops = new Set<string>();
    const videos = (this.faceIndex && this.faceIndex.videos) || {};
    Object.keys(videos).forEach((hash) => {
      const entry = videos[hash];
      if (!entry) {
        return;
      }
      const displayGroups: FaceGroupForDisplay[] = [];
      const pushGroup = (group: PersonGroupInfo) => {
        const owner = group.personId || '';
        if (!groupsByPerson.has(owner)) {
          groupsByPerson.set(owner, []);
        }
        groupsByPerson.get(owner).push(group);
      };
      if (entry.groups) {
        entry.groups.forEach((summary) => {
          if (!summary.representativeFaceId) {
            return;
          }
          displayCrops.add(summary.representativeFaceId);
          const times = [...summary.times].sort((a, b) => a - b);
          pushGroup({
            key: hash + '#' + summary.groupId,
            videoHash: hash,
            groupId: summary.groupId,
            representativeFaceId: summary.representativeFaceId,
            faceCount: summary.faceCount,
            times,
            personId: summary.personId || '',
          });
          displayGroups.push({
            groupId: summary.groupId,
            representativeFaceId: summary.representativeFaceId,
            times,
            personId: summary.personId || '',
          });
        });
      } else if (entry.faces) {
        // Legacy full-record shape (Electron): aggregate per group.
        const byKey = new Map<string, PersonGroupInfo>();
        entry.faces.forEach((face) => {
          if (face.groupId < 0) {
            return;
          }
          const key = hash + '#' + face.groupId;
          if (!byKey.has(key)) {
            byKey.set(key, {
              key,
              videoHash: hash,
              groupId: face.groupId,
              representativeFaceId: '',
              faceCount: 0,
              times: [],
              personId: face.personId || '',
            });
          }
          const group = byKey.get(key);
          group.faceCount++;
          group.times.push(face.t);
          if (face.personId) {
            group.personId = face.personId;
          }
          if (face.representative) {
            group.representativeFaceId = face.faceId;
          }
        });
        byKey.forEach((group) => {
          group.times.sort((a, b) => a - b);
          if (!group.representativeFaceId) {
            return;
          }
          displayCrops.add(group.representativeFaceId);
          pushGroup(group);
          displayGroups.push({
            groupId: group.groupId,
            representativeFaceId: group.representativeFaceId,
            times: group.times,
            personId: group.personId,
          });
        });
      }
      groupsByVideo.set(hash, displayGroups);
    });
    const byFaceCountThenKey = (a: PersonGroupInfo, b: PersonGroupInfo) =>
      (b.faceCount - a.faceCount) || (a.key < b.key ? -1 : 1);
    groupsByPerson.forEach((list) => list.sort(byFaceCountThenKey));
    this.groupsByPersonMap = groupsByPerson;
    this.faceGroupsByVideoMap = groupsByVideo;

    const earliest = new Map<string, number>();
    groupsByPerson.forEach((list, personId) => {
      if (!personId) {
        return;
      }
      let min: number = undefined;
      list.forEach((group) => group.times.forEach((t) => {
        if (min === undefined || t < min) {
          min = t;
        }
      }));
      if (min !== undefined) {
        earliest.set(personId, min);
      }
    });
    this.earliestByPersonMap = earliest;
    this.displayCropFaceIds = displayCrops;
  }

  /**
   * Whether a 256px display crop exists for this face (only group
   * representatives got one at scan time). Faces without one must be
   * shown via their aligned crop instead.
   */
  hasDisplayCrop(faceId: string): boolean {
    return this.displayCropFaceIds.has(faceId);
  }

  /** Earliest sampled second this person was detected at (undefined if none). */
  earliestTimeOfPerson(personId: string): number {
    return this.earliestByPersonMap.get(personId);
  }

  /**
   * Play a video file from a detected-face timestamp. This is used
   * only by the explicit timecode chips, so it always seeks (unlike
   * HomeComponent's thumbnail-click path, which still honors the
   * global openAtTimestamp toggle). Seeking mirrors HomeComponent's
   * player argument logic: VLC/mpv seconds, MPC milliseconds,
   * PotPlayer seconds. Without a preferred player this falls back to
   * the OS default opening (no seek possible).
   */
  playVideoAt(fullPath: string, seconds: number, preferredPlayer: string, playerArgs: string, _openAtTimestamp?: boolean): void {
    if (!preferredPlayer) {
      (window as any).myElectron.sendToMain('open-media-file', fullPath);
      return;
    }
    let timestampArgs = '';
    const player = preferredPlayer.toLowerCase();
    if (player.includes('vlc')) {
      timestampArgs = '--start-time=' + seconds.toString();
    } else if (player.includes('mpc')) {
      timestampArgs = '/start ' + (1000 * seconds).toString();
    } else if (player.includes('pot')) {
      timestampArgs = '/seek=' + seconds.toString();
    } else if (player.includes('mpv')) {
      timestampArgs = '--start=' + seconds.toString();
    }
    const finalArgs = (timestampArgs + ' ' + (playerArgs || '')).trim();
    (window as any).myElectron.sendToMain('open-media-file-at-timestamp', preferredPlayer, fullPath, finalArgs);
  }

  /**
   * All (video, group)s belonging to a person, across videos (Phase 3).
   * Pass '' for the groups no person currently owns (unassigned),
   * e.g. after a group was manually moved back to unassigned.
   */
  groupsOfPerson(personId: string): PersonGroupInfo[] {
    return this.groupsByPersonMap.get(personId) || [];
  }

  sendSettings(settings: FaceSettings): void {
    (window as any).myElectron.sendToMain('face-settings-updated', settings);
  }

  /** One-click download of the given pack's model files (Tauri only) */
  requestModelDownload(pack: string): void {
    this.downloadProgress = { pack, stage: 'downloading', received: 0, total: 0, message: '' };
    (window as any).myElectron.sendToMain('face-download-models', pack);
  }

  cancelModelDownload(): void {
    (window as any).myElectron.sendToMain('face-download-cancel');
  }

  /**
   * Faces of one video, grouped by their within-video group (§5.5),
   * ordered by representative quality (the index already stores them
   * in that order). Empty when the video has no face data.
   */
  faceGroupsForVideo(hash: string): FaceGroupForDisplay[] {
    return this.faceGroupsByVideoMap.get(hash) || [];
  }

}
