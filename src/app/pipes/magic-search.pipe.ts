import type { PipeTransform } from '@angular/core';
import { Pipe } from '@angular/core';

import { TranslateService } from '@ngx-translate/core';

import { FaceService } from './../services/face.service';

import type { ImageElement } from '../../../interfaces/final-object.interface';

@Pipe({
  standalone: false,
  name: 'magicSearchPipe'
})
export class MagicSearchPipe implements PipeTransform {

  // Lowercased display name per person ID, rebuilt whenever the face index
  // version changes (personsVersion bumps on every index receipt) or the
  // UI language changes (fallback labels are localized).
  private cachedPersonsVersion = -1;
  private cachedLanguage = '';
  private nameByPersonId = new Map<string, string>();

  constructor(
    private faceService: FaceService,
    private translate: TranslateService,
  ) { }

  private personNameMap(): Map<string, string> {
    // ngx-translate v18 exposes currentLang as a signal.
    const currentLanguage = this.translate.currentLang();
    if (this.cachedPersonsVersion !== this.faceService.personsVersion
      || this.cachedLanguage !== currentLanguage) {
      this.cachedPersonsVersion = this.faceService.personsVersion;
      this.cachedLanguage = currentLanguage;
      this.nameByPersonId = new Map<string, string>();
      for (const person of this.faceService.persons) {
        const displayName = person.name
          || this.translate.instant('PERSONS.unnamed', { num: this.faceService.personNumber(person) });
        this.nameByPersonId.set(person.personId, displayName.toLowerCase());
      }
    }
    return this.nameByPersonId;
  }

  /**
   * Return only items that match search string
   * @param finalArray
   * @param searchString  the search string
   */
  transform(finalArray: ImageElement[], searchString?: string): ImageElement[] {
    if (searchString === '') {
      return finalArray;
    } else {
      const needle = searchString.toLowerCase();
      const personNames = this.personNameMap();
      return finalArray.filter(item =>
        item.partialPath.toLowerCase().indexOf(needle) !== -1
        || item.fileName.toLowerCase().indexOf(needle) !== -1
        || (item.tags && item.tags.join().toLowerCase().indexOf(needle) !== -1)
        // Person names (or the "Person N" fallback label) of everyone in the video
        || (item.persons && item.persons.some(personId => (personNames.get(personId) || '').indexOf(needle) !== -1))
      );
    }
  }
}
