import { Injectable } from '@angular/core';

import type { DefaultScreenEmission, StarEmission } from '../components/sheet/sheet.component';
import type { ImageElement } from './../../../interfaces/final-object.interface';
import type { TagEmission } from './../../../interfaces/shared-interfaces';
import type { YearEmission} from './../components/views/details/details.component';

@Injectable({ providedIn: 'root' })
export class ImageElementService {

  public finalArrayNeedsSaving = false;
  public forceStarFilterUpdate = true;
  public imageElements: ImageElement[] = [];

  constructor() { }

  /**
   * Replace one element with a new object (immutable update), optionally
   * refreshing the array reference so pure gallery pipes re-run and OnPush
   * gallery items receive the new reference. Batch callers pass
   * refresh=false per element and call refreshArrayRef() once afterwards.
   */
  replaceElementAt(index: number, replacement: ImageElement, refresh = true): void {
    if (this.imageElements[index] !== undefined) {
      this.imageElements[index] = replacement;
      if (refresh) {
        this.refreshArrayRef();
      }
    }
  }

  /** Immutable single-element patch; see replaceElementAt. */
  updateElementAt(index: number, patch: Partial<ImageElement>, refresh = true): void {
    const element = this.imageElements[index];
    if (element !== undefined) {
      this.replaceElementAt(index, { ...element, ...patch }, refresh);
    }
  }

  /** Give imageElements a fresh array reference (forces pure pipes to re-run). */
  refreshArrayRef(): void {
    this.imageElements = this.imageElements.slice();
  }

  /**
   * Update imageElements with emission of element
   * @param emission
   */
  HandleEmission(emission: YearEmission | StarEmission | TagEmission | DefaultScreenEmission): void {
    const index: number = emission.index;

    if (       'year' in emission) {

      this.updateElementAt(index, { year: (emission as YearEmission).year });

    } else if ('stars' in emission) {

      this.updateElementAt(index, { stars: (emission as StarEmission).stars });
      this.forceStarFilterUpdate = !this.forceStarFilterUpdate;

    } else if ('defaultScreen' in emission) {

      this.updateElementAt(index, { defaultScreen: (emission as DefaultScreenEmission).defaultScreen });

    } else if ('tag' in emission) {

      this.handleTagEmission(emission as TagEmission);

    } else {
      console.log('THIS SHOULD NOT HAPPEN!');
    }

    this.finalArrayNeedsSaving = true;
  }

  /**
   * Searches through the `finalArray` and updates the file name and display name
   * Should not error out if two files have the same name
   */
  replaceFileNameInFinalArray(renameTo: string, oldFileName: string, index: number): void {
    const element = this.imageElements[index];
    if (element && element.fileName === oldFileName) {
      this.updateElementAt(index, {
        fileName: renameTo,
        cleanName: renameTo.slice().substr(0, renameTo.lastIndexOf('.'))
      });
    }

    this.finalArrayNeedsSaving = true;
  }

  /**
   * Update number of times played & the `lastPlayed` date
   * @param index
   */
  updateNumberOfTimesPlayed(index: number): void {
    const element = this.imageElements[index];
    if (!element) {
      return;
    }

    this.updateElementAt(index, {
      lastPlayed: Date.now(), // update `lastPlayed`
      timesPlayed: (element.timesPlayed || 0) + 1 // update `timesPlayed`
    });

    this.finalArrayNeedsSaving = true;
  }

  /**
   * Toggle heart
   */
  toggleHeart(index: number): void {
    if (this.imageElements[index].stars == 5.5) { // "un-favorite" the video
      this.HandleEmission({
        index: index,
        stars: 0.5
      });
    } else { // "favorite" the video
      this.HandleEmission({
        index: index,
        stars: 5.5
      });
    }
  }

  /**
   * Update playlist field
   */
  updatePlaylist(index: number): void {
    const element = this.imageElements[index];
    if (element.playlist) {
      const replacement = { ...element };
      delete replacement.playlist;
      this.replaceElementAt(index, replacement);
    } else {
      this.updateElementAt(index, { playlist: Date.now() });
    }

    this.finalArrayNeedsSaving = true;
  }

  /**
   * Clear out the playlist
   */
  emptyPlaylist(): void {
    let cleared = false;
    this.imageElements.forEach((element, index) => {
      if (element.playlist) {
        const replacement = { ...element };
        delete replacement.playlist;
        this.replaceElementAt(index, replacement, false);
        cleared = true;
      }
    });
    if (cleared) {
      this.refreshArrayRef();
    }
  }

  private handleTagEmission(emission: TagEmission): void {
    const position: number = emission.index;
    const element = this.imageElements[position];

    if (emission.type === 'add') {

      this.updateElementAt(position, { tags: [...(element.tags || []), emission.tag] });

    } else {

      this.updateElementAt(position, { tags: (element.tags || []).filter((tag) => tag !== emission.tag) });

    }
  }

}
