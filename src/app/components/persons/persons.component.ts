import { ChangeDetectionStrategy, ChangeDetectorRef, Component, HostListener, input, output, type OnDestroy } from '@angular/core';

import { TranslateService } from '@ngx-translate/core';

import { FaceService, type PersonFaceInfo, type PersonGroupInfo } from '../../services/face.service';
import { ImageElementService } from '../../services/image-element.service';
import { FilePathService } from '../views/file-path.service';

import type { PersonRecord } from '../../../../node/face/face-types';

/**
 * Person list view (design doc §8.2): a grid of person cards with the
 * representative face, an editable name, video/face counts and -- when
 * the attributes feature is on -- the per-person aggregates (§5.8).
 *
 * Phase 3 adds the manual corrections: merging people (multi-select),
 * splitting / moving (video, group)s between people or back to
 * unassigned, and pinning a person's representative face. Merges,
 * splits and moves are destructive, so each runs through a two-step
 * confirm (first click arms the action, second click executes). The
 * edits themselves are pins in the face index (see node/face), so they
 * survive re-clustering.
 */
@Component({
  standalone: false,
  selector: 'app-persons',
  templateUrl: './persons.component.html',
  changeDetection: ChangeDetectionStrategy.Eager,
  styleUrls: ['./persons.component.scss']
})
export class PersonsComponent implements OnDestroy {

  readonly folderPath = input<string>();
  readonly hubName = input<string>();
  readonly darkMode = input<boolean>();
  readonly attributesEnabled = input<boolean>(false);
  readonly preferredVideoPlayer = input<string>('');
  readonly videoPlayerArgs = input<string>('');
  readonly openAtTimestamp = input<boolean>(false);

  readonly personClicked = output<string>();
  readonly scanRequested = output<void>();

  editingPersonId = '';
  editingName = '';

  // --- Phase 3: merge mode ---
  mergeMode = false;
  mergeSelection = new Set<string>();
  mergeArmed = false;

  // --- Phase 3: per-person group editing ---
  expandedPersonId = '';
  groupSelection = new Set<string>();
  moveTarget = '';              // personId | '__new__' (split) | '__none__' (unassigned)
  groupActionArmed = false;

  // --- Phase 3: unassigned groups ---
  unassignedMoveTarget = '';

  constructor(
    public faceService: FaceService,
    public filePathService: FilePathService,
    private translate: TranslateService,
    public imageElementService: ImageElementService,
    private cd: ChangeDetectorRef
  ) { }

  // Sorted-persons memo, keyed by the face index version: the template
  // calls persons() several times per change-detection cycle.
  private cachedPersonsList: PersonRecord[] = null;
  private cachedPersonsVersion = -1;

  /** Visible persons first (most videos first), hidden ones last. */
  persons(): PersonRecord[] {
    const version = this.faceService.personsVersion;
    if (this.cachedPersonsList === null || this.cachedPersonsVersion !== version) {
      this.cachedPersonsVersion = version;
      this.cachedPersonsList = [...this.faceService.persons].sort((a, b) => {
        if (a.hidden !== b.hidden) {
          return a.hidden ? 1 : -1;
        }
        return (b.videoHashes.length - a.videoHashes.length) || (b.faceCount - a.faceCount);
      });
    }
    return this.cachedPersonsList;
  }

  // --- Windowed grid rendering -------------------------------------
  // Rendering thousands of cards (each with an eager <img>) freezes
  // the view. Render an initial window and grow it as the scroll
  // container nears the bottom; variable card heights make true
  // virtual-scrolling unsound here, windowing keeps the CSS grid.
  visibleCount = 200;
  expandedGroupLimit = 100;
  unassignedGroupLimit = 100;

  visiblePersons(): PersonRecord[] {
    return this.persons().slice(0, this.visibleCount);
  }

  hasMorePersons(): boolean {
    return this.visibleCount < this.persons().length;
  }

  onPersonsScroll(event: Event): void {
    const el = event.target as HTMLElement;
    if (el.scrollHeight - el.scrollTop - el.clientHeight < 600 && this.hasMorePersons()) {
      this.visibleCount += 200;
    }
  }

  visibleExpandedGroups(person: PersonRecord): PersonGroupInfo[] {
    return this.groupsOf(person).slice(0, this.expandedGroupLimit);
  }

  visibleUnassignedGroups(): PersonGroupInfo[] {
    return this.unassignedGroups().slice(0, this.unassignedGroupLimit);
  }

  // --- Hover face cycling ------------------------------------------
  // While a card is hovered, its crop cycles through the person's
  // group representative crops (one per appearance), like a video
  // thumbnail strip. The currently shown crop can be pinned as the
  // person's thumbnail via the pin button. Auto-cycling is disabled
  // under prefers-reduced-motion (the pin button still works).
  hoveredPersonId = '';
  cycleIndex = 0;
  cycleTimer: ReturnType<typeof setInterval> | null = null; // SPIKE DEBUG: public for template diagnostics
  readonly reducedMotion = // SPIKE DEBUG: public for template diagnostics
    typeof window !== 'undefined' && window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  ngOnDestroy(): void {
    this.stopCycle();
  }

  private stopCycle(): void {
    if (this.cycleTimer !== null) {
      clearInterval(this.cycleTimer);
      this.cycleTimer = null;
    }
  }

  /** Representative face crop of every group this person appears in. */
  cardReps(person: PersonRecord): string[] {
    return this.faceService
      .groupsOfPerson(person.personId)
      .map((g) => g.representativeFaceId)
      .filter((faceId) => !!faceId);
  }

  /** Face whose crop the card currently shows. */
  currentFaceId(person: PersonRecord): string {
    if (this.hoveredPersonId !== person.personId) {
      return person.representativeFaceId;
    }
    const reps = this.cardReps(person);
    if (reps.length === 0) {
      return person.representativeFaceId;
    }
    return reps[this.cycleIndex % reps.length];
  }

  onCardEnter(person: PersonRecord): void {
    this.hoveredPersonId = person.personId;
    const reps = this.cardReps(person);
    const start = reps.indexOf(person.representativeFaceId);
    this.cycleIndex = start >= 0 ? start : 0;
    this.stopCycle();
    if (reps.length > 1 && !this.reducedMotion) {
      this.cycleTimer = setInterval(() => {
        this.cycleIndex++;
        // SPIKE (zoneless): interval callbacks do not schedule CD. Use a
        // synchronous local check instead of markForCheck, whose scheduled
        // cycle did not reliably re-render the cycling crop in this view.
        this.cd.detectChanges();
      }, 800);
    }
  }

  onCardLeave(): void {
    this.hoveredPersonId = '';
    this.stopCycle();
  }

  // --- Detected-faces viewer (right-click a card) -------------------
  // Shows every face the detector kept for this person (aligned crops
  // with their seconds), so misdetections are visible and any face can
  // be pinned as the person's thumbnail with one click.
  viewerPersonId = '';

  onCardContextMenu(event: MouseEvent, person: PersonRecord): void {
    event.preventDefault();
    this.viewerPersonId = person.personId;
    this.faceSelection.clear();
    this.closeFaceMenu();
    this.faceService.requestPersonFaces(person.personId);
    setTimeout(() => {
      document.querySelector('.faces-viewer')?.scrollIntoView({ behavior: this.reducedMotion ? 'auto' : 'smooth' });
    }, 60);
  }

  viewerPerson(): PersonRecord {
    return this.faceService.personById(this.viewerPersonId);
  }

  viewerFaces() {
    return this.faceService.personFaces(this.viewerPersonId) || [];
  }

  closeFacesViewer(): void {
    this.viewerPersonId = '';
    this.faceSelection.clear();
    this.closeFaceMenu();
  }

  // Multi-selection + context menu in the viewer. Nothing destructive
  // happens on a bare click/right-click: exclusion/restore/pin only
  // run from an explicit menu choice (accident-safe).
  faceSelection = new Set<string>();
  faceMenuOpen = false;
  faceMenuX = 0;
  faceMenuY = 0;

  onFaceClick(event: MouseEvent, face: PersonFaceInfo): void {
    if (event.ctrlKey || event.metaKey) {
      if (this.faceSelection.has(face.faceId)) {
        this.faceSelection.delete(face.faceId);
      } else {
        this.faceSelection.add(face.faceId);
      }
      return;
    }
    this.faceSelection = new Set([face.faceId]);
    if (!face.excluded && this.viewerPersonId) {
      this.faceService.setPersonRepresentative(this.viewerPersonId, face.faceId);
    }
  }

  onFaceContextMenu(event: MouseEvent, face: PersonFaceInfo): void {
    event.preventDefault();
    if (!this.faceSelection.has(face.faceId)) {
      this.faceSelection = new Set([face.faceId]);
    }
    this.faceMenuX = Math.min(event.clientX, window.innerWidth - 210);
    this.faceMenuY = Math.min(event.clientY, window.innerHeight - 130);
    this.faceMenuOpen = true;
  }

  closeFaceMenu(): void {
    this.faceMenuOpen = false;
  }

  @HostListener('document:keydown.escape')
  onEscapeKey(): void {
    this.closeFaceMenu();
  }

  selectedFaces(): PersonFaceInfo[] {
    return this.viewerFaces().filter((f) => this.faceSelection.has(f.faceId));
  }

  selectedExcludableCount(): number {
    return this.selectedFaces().filter((f) => !f.excluded).length;
  }

  selectedRestorableCount(): number {
    return this.selectedFaces().filter((f) => f.excluded).length;
  }

  menuExcludeSelected(): void {
    this.selectedFaces()
      .filter((f) => !f.excluded)
      .forEach((f) => this.faceService.setFaceExcluded(f.faceId, true));
    this.faceSelection.clear();
    this.closeFaceMenu();
  }

  menuRestoreSelected(): void {
    this.selectedFaces()
      .filter((f) => f.excluded)
      .forEach((f) => this.faceService.setFaceExcluded(f.faceId, false));
    this.faceSelection.clear();
    this.closeFaceMenu();
  }

  menuSetRepresentative(): void {
    const [face] = this.selectedFaces();
    if (face && !face.excluded && this.viewerPersonId) {
      this.faceService.setPersonRepresentative(this.viewerPersonId, face.faceId);
    }
    this.closeFaceMenu();
  }

  faceAlignedPath(faceId: string): string {
    return this.filePathService.createFaceAlignedPath(this.folderPath(), this.hubName(), faceId);
  }

  /**
   * Faces whose 256px display crop does not exist (only group
   * representatives got one at scan time; a pinned representative
   * from another face has none). Remembered per face ID so cropPath
   * serves the aligned crop instead — including after hover-cycling
   * away and back, where a one-shot <img> fallback would be undone
   * by the binding re-setting the broken display-crop URL.
   */
  private missingDisplayCrops = new Set<string>();

  cropPath(person: PersonRecord): string {
    const faceId = this.currentFaceId(person);
    return this.missingDisplayCrops.has(faceId) || !this.faceService.hasDisplayCrop(faceId)
      ? this.faceAlignedPath(faceId)
      : this.filePathService.createFaceCropPath(this.folderPath(), this.hubName(), faceId);
  }

  onCropError(event: Event, person: PersonRecord): void {
    this.missingDisplayCrops.add(this.currentFaceId(person));
  }

  groupCropPath(group: PersonGroupInfo): string {
    return this.filePathService.createFaceCropPath(this.folderPath(), this.hubName(), group.representativeFaceId);
  }

  personLabel(person: PersonRecord): string {
    return person.name || this.translate.instant('PERSONS.unnamed', { num: this.faceService.personNumber(person) });
  }

  startEdit(person: PersonRecord): void {
    this.editingPersonId = person.personId;
    this.editingName = person.name;
  }

  commitEdit(person: PersonRecord): void {
    if (this.editingPersonId !== person.personId) {
      return;
    }
    this.editingPersonId = '';
    if (this.editingName.trim() !== person.name) {
      this.faceService.renamePerson(person.personId, this.editingName);
    }
  }

  toggleHidden(person: PersonRecord): void {
    this.faceService.setPersonHidden(person.personId, !person.hidden);
  }

  recluster(): void {
    this.faceService.requestRecluster(this.imageElementService.imageElements);
  }

  recalcAttributes(): void {
    this.faceService.requestAttributes(this.imageElementService.imageElements);
  }

  /** "♂ · 30s · 93%" -- sex symbol, age band, majority agreement (§5.8). */
  attributeLabel(person: PersonRecord): string {
    if (!person.attributes) {
      return '';
    }
    const attr = person.attributes;
    const symbol = attr.sex === 'M' ? '♂' : '♀';
    const band = Math.floor(attr.ageMedian / 10) * 10;
    return symbol + ' · ' + band + 's · ' + Math.round(attr.sexAgreement * 100) + '%';
  }

  // ------------------------------------------------------------------
  // Phase 3: merging
  // ------------------------------------------------------------------

  toggleMergeMode(): void {
    this.mergeMode = !this.mergeMode;
    this.mergeSelection.clear();
    this.mergeArmed = false;
  }

  toggleMergeSelection(personId: string): void {
    if (this.mergeSelection.has(personId)) {
      this.mergeSelection.delete(personId);
    } else {
      this.mergeSelection.add(personId);
    }
    this.mergeArmed = false;
  }

  /**
   * Ctrl/Cmd+click toggles merge selection directly (and enters merge
   * mode so the merge bar appears); a plain click keeps the existing
   * filter behavior handled by the crop image.
   */
  onCardClick(event: MouseEvent, person: PersonRecord): void {
    if (!event.ctrlKey && !event.metaKey) {
      return;
    }
    event.preventDefault();
    this.mergeMode = true;
    this.toggleMergeSelection(person.personId);
  }

  onCropClick(event: MouseEvent, person: PersonRecord): void {
    if (event.ctrlKey || event.metaKey) {
      return; // handled by onCardClick (merge selection)
    }
    this.personClicked.emit(person.personId);
  }

  /** Earliest sampled second this person appears at ("first at 0:44"). */
  earliestLabel(person: PersonRecord): string {
    const t = this.faceService.earliestTimeOfPerson(person.personId);
    return t === undefined ? '' : this.formatTime(t);
  }

  /** Unique, sorted detection seconds of a group for the time chips. */
  displayTimes(group: PersonGroupInfo): number[] {
    return [...new Set(group.times)].sort((a, b) => a - b);
  }

  /** Play the group's video from a detected second. */
  playGroupAt(group: PersonGroupInfo, seconds: number): void {
    const element = this.imageElementService.imageElements.find((e) => e.hash === group.videoHash);
    if (!element) {
      return;
    }
    const fullPath = this.filePathService.getPathFromImageElement(element);
    this.faceService.playVideoAt(
      fullPath,
      seconds,
      this.preferredVideoPlayer(),
      this.videoPlayerArgs(),
      this.openAtTimestamp()
    );
  }

  /** First click arms the confirm, second click executes the merge. */
  requestMerge(): void {
    if (this.mergeSelection.size < 2) {
      return;
    }
    if (!this.mergeArmed) {
      this.mergeArmed = true;
      return;
    }
    this.faceService.mergePersons([...this.mergeSelection]);
    this.mergeMode = false;
    this.mergeSelection.clear();
    this.mergeArmed = false;
  }

  // ------------------------------------------------------------------
  // Phase 3: group-level editing (split / move / representative)
  // ------------------------------------------------------------------

  toggleGroups(person: PersonRecord): void {
    this.expandedPersonId = this.expandedPersonId === person.personId ? '' : person.personId;
    this.groupSelection.clear();
    this.moveTarget = '';
    this.groupActionArmed = false;
    this.expandedGroupLimit = 100;
  }

  expandedPerson(): PersonRecord {
    return this.faceService.personById(this.expandedPersonId);
  }

  groupsOf(person: PersonRecord): PersonGroupInfo[] {
    return this.faceService.groupsOfPerson(person.personId);
  }

  unassignedGroups(): PersonGroupInfo[] {
    return this.faceService.groupsOfPerson('');
  }

  toggleGroupSelection(key: string): void {
    if (this.groupSelection.has(key)) {
      this.groupSelection.delete(key);
    } else {
      this.groupSelection.add(key);
    }
    this.groupActionArmed = false;
  }

  /** A split must move a proper subset of the person's groups. */
  canSplitSelected(person: PersonRecord): boolean {
    const total = this.groupsOf(person).length;
    return this.groupSelection.size > 0 && this.groupSelection.size < total;
  }

  groupActionPossible(person: PersonRecord): boolean {
    if (this.groupSelection.size === 0 || this.moveTarget === '') {
      return false;
    }
    return this.moveTarget !== '__new__' || this.canSplitSelected(person);
  }

  /** First click arms the confirm, second click executes split/move. */
  requestGroupAction(person: PersonRecord): void {
    if (!this.groupActionPossible(person)) {
      return;
    }
    if (!this.groupActionArmed) {
      this.groupActionArmed = true;
      return;
    }
    const keys = [...this.groupSelection];
    if (this.moveTarget === '__new__') {
      this.faceService.splitPerson(person.personId, keys);
    } else {
      this.faceService.moveGroups(keys, this.moveTarget === '__none__' ? null : this.moveTarget);
    }
    this.groupSelection.clear();
    this.moveTarget = '';
    this.groupActionArmed = false;
  }

  /** Other people the selected groups can be moved to. */
  moveTargetPersons(person: PersonRecord): PersonRecord[] {
    return this.faceService.persons.filter((p) => p.personId !== person.personId);
  }

  isRepresentativeGroup(person: PersonRecord, group: PersonGroupInfo): boolean {
    return person.representativeFaceId === group.representativeFaceId;
  }

  setRepresentative(person: PersonRecord, group: PersonGroupInfo): void {
    this.faceService.setPersonRepresentative(person.personId, group.representativeFaceId);
  }

  /** Move one unassigned group to the chosen person (reversible, no confirm). */
  moveUnassignedGroup(group: PersonGroupInfo): void {
    if (this.unassignedMoveTarget === '') {
      return;
    }
    this.faceService.moveGroups([group.key], this.unassignedMoveTarget);
  }

  formatTime(seconds: number): string {
    const total = Math.max(0, Math.floor(seconds));
    const m = Math.floor(total / 60);
    const s = total % 60;
    return m + ':' + String(s).padStart(2, '0');
  }

}
