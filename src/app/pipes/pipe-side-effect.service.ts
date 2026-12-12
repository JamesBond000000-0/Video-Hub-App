import { Injectable } from '@angular/core';

import { BehaviorSubject } from 'rxjs';

import { ImageElementService } from './../services/image-element.service';

import type { ImageElement } from '../../../interfaces/final-object.interface';

@Injectable()
export class PipeSideEffectService {

  constructor(
    private imageElementService: ImageElementService,
  ) { }

  cachedTotal = 0;

  galleryShowing: ImageElement[] = [];

  searchResults: BehaviorSubject<number> = new BehaviorSubject(0);

  regexError: BehaviorSubject<boolean> = new BehaviorSubject(false);

  /**
   * Update the searchResults BehaviorSubject (to show total number of videos showing in gallery)
   * @param total
   */
  showResults(total: number): void {

    if (this.cachedTotal !== total) {
      this.cachedTotal = total;
      this.searchResults.next(this.cachedTotal);
    }

  }

  /**
   * Set all displayed videos to selected (immutable replacement in
   * ImageElementService; the refreshed array reference makes the gallery
   * pipes re-run so galleryShowing and OnPush items pick up the new refs)
   */
  selectAll(): void {
    this.galleryShowing.forEach((element: ImageElement) => {
      this.imageElementService.updateElementAt(element.index, { selected: true }, false);
    });
    this.imageElementService.refreshArrayRef();
  }

  /**
   * Set all displayed videos to unselected
   */
  selectNone(): void {
    this.galleryShowing.forEach((element: ImageElement) => {
      this.imageElementService.updateElementAt(element.index, { selected: false }, false);
    });
    this.imageElementService.refreshArrayRef();
  }

  /**
   * If pipe has an
   * @param error
   */
  regexPipeError(error: boolean) {
    this.regexError.next(error);
  }

  /**
   * Playlist pipe stores what is currently showing in the gallery
   * @param results
   */
  saveCurrentResults(results: ImageElement[]): void {
    this.galleryShowing = results;
  }

}
